# Project Specification: f(ast) pixiv (`fpixiv`)

## 1. Goal & Core Philosophy
**f(ast) pixiv** (`fpixiv`) is a desktop-first, stripped-down Pixiv artwork viewer engineered for **near-instant perceived load times, fluid scrolling, zero layout shift, and minimal system footprint**—feeling like a native local photo gallery rather than a sluggish web browser.

**Non-goals (v1):** No novels, FANBOX, pixivision, social feeds, or complex user-profile management. Every architectural decision prioritizes **viewing speed, boolean tag filtering, instant multi-page browsing, similar-image discovery, and lazy on-demand comments**.

---

## 2. Tech Stack
- **Shell / Desktop Framework:** Tauri v2 (`tauri`, `tauri-plugin-deep-link`, `tauri-plugin-single-instance`).
- **Backend Language:** Rust (Edition 2021, `tokio` async runtime).
  - **HTTP Client:** `reqwest` v0.12 (`rustls-tls`, HTTP/2 multiplexing, connection pooling `pool_max_idle_per_host(16)`, `gzip`/`brotli`).
  - **Concurrency / Prefetching:** `tokio::sync::Semaphore` + `BinaryHeap` priority queue (`P0–P3`) + `tokio_util::sync::CancellationToken`.
  - **Two-Tier Cache:** `moka::future::Cache` (L1 bounded in-memory LRU) + `rusqlite` in SQLite WAL mode with flat `.bin` blobs on disk (L2 LRU).
  - **Credentials:** `keyring` crate (OS-native keychain/credential manager).
  - **Custom Protocol:** Asynchronous `pximg://` Tauri URI scheme handler (`register_asynchronous_uri_scheme_protocol`).
  - **Serialization:** `serde` + `serde_json` (lean custom Pixiv API client; no heavy third-party Pixiv wrapper crates).
  - **Release Profile:** `lto = "thin"`, `codegen-units = 1`, `opt-level = 3`, `strip = true`.
- **Frontend:** SolidJS + TypeScript + Vite + Tailwind CSS v4 (fine-grained reactivity with zero Virtual DOM overhead).

---

## 3. Core Architecture & Performance Pipeline

### 3.1 Custom Image Protocol (`pximg://`) & Shared HTTP/2 Pool
Pixiv's CDN (`i.pximg.net`) returns `403 Forbidden` without `Referer: https://www.pixiv.net/`.
- The frontend never touches `i.pximg.net` directly; it requests:
  `pximg://asset/<tier>/<illust_id>_p<page>.<ext>?url=<encoded_url>`
- `src-tauri/src/proxy/mod.rs` validates `https://` Pixiv CDN hosts (`i.pximg.net`, `s.pximg.net`, `*.pximg.net`), resolves via `L1 -> L2 -> Network`, and responds with `Content-Type`, `Cache-Control: public, max-age=31536000, immutable`, and `Access-Control-Allow-Origin: *`.
- `src-tauri/src/proxy/client.rs` builds a single shared `reqwest::Client` reused across both `ImageProxy` and `PixivClient` (`rustls-tls`, HTTP/2 adaptive window & keep-alive, `Referer: https://www.pixiv.net/`).

### 3.2 Two-Tier Caching & Startup Warm-Up
1. **L1 Memory Cache (`src-tauri/src/cache/l1.rs`):**
   - Bounded `moka::future::Cache<String, CachedImage>` weighted by payload byte size (default `512 MiB`).
2. **L2 Disk Cache (`src-tauri/src/cache/l2.rs`):**
   - SQLite WAL index (`cache_entries`: `key`, `file_path`, `size_bytes`, `last_accessed_at`, `content_type`, `illust_id`) + atomic `.tmp` -> `.bin` blob writes on disk.
   - Configurable disk limit (`1 GiB`, `2 GiB`, or `5 GiB` default) enforced on write and by a 60s background eviction worker.
   - **Zero Idle Wakeups:** Tracks an `AtomicBool` (`dirty`) so the 60s background eviction worker skips SQLite queries completely when no new writes occurred.
   - **Startup L2 → L1 Warm-Up:** `spawn_startup_warmup(40)` asynchronously promotes the 40 most recently accessed L2 entries into L1 RAM on app boot.
3. **Request Deduplication (Singleflight — `src-tauri/src/proxy/singleflight.rs`):**
   - Uses `tokio::sync::watch` channels keyed by `<illust_id>_p<page>_<tier>` so concurrent callers (e.g. UI + prefetcher) share one upstream HTTP request and receive zero-copy `bytes::Bytes` clones.

### 3.3 Progressive "Blur-Up" & Zero-Reblur Cache
1. `VirtualGrid` displays `medium` thumbnails so `medium` is already cached in L1/L2 when opening any artwork.
2. `ProgressiveImage.tsx` maintains a bounded `BoundedSet<string>(400)` (`decodedHiResUrls`):
   - If the target `large`/`original` URL was already decoded, it renders at `0ms` with zero blur.
   - Otherwise it immediately renders cached `medium` (subtle `blur-[2px]`), fetches `large`, calls `await img.decode()` off the render path, and swaps cleanly in a single frame.

### 3.4 Windowed Multi-Image Prefetcher (`src-tauri/src/prefetch/mod.rs`)
- **Priority Tiers (`BinaryHeap`):**
  - `P0`: Current visible page (`n`).
  - `Hover`: Predictive hover preload (`n..n+2` `Large`, `90ms` intent, cancelled on leave/blur).
  - `P1`: `n+1`, `n+2`, and `n-1` (pages leaving `n ± 2` are cancelled).
  - `P2`: `n+3..n+6` (or all remaining pages when `page_count <= 20`), plus `Original` quality for current page `n` when viewing `Large`.
  - `P3`: `Original` quality for `n+1`, neighbor artworks (`idx+1..idx+3`, `idx-1`), related thumbnails, and next-page feed thumbnails (20 items).
- **Concurrency & Cancellation:**
  - `tokio::sync::Semaphore` defaults to `4` concurrent streams (configurable `2–8` in Nerd Settings), acquired *before* popping the heap.
  - Jumping pages or closing the viewer immediately cancels the active `CancellationToken` for stale tasks and emits `"prefetch-progress"` Tauri events to update `PrefetchBar.tsx`.

---

## 4. Authentication & API Integration

### 4.1 External Browser OAuth PKCE + OS Keyring (`src-tauri/src/api/auth.rs`)
- **Zero In-App Password Entry:** `start_browser_pkce_login` generates a SHA-256 PKCE `code_verifier` / `code_challenge` and opens Pixiv's login URL in the user's system browser.
- **OS Deep-Link Callback:** `tauri-plugin-deep-link` + `tauri-plugin-single-instance` registers the `pixiv://` scheme (`x-scheme-handler/pixiv` on Linux, Registry on Windows, `CFBundleURLTypes` on macOS). When the browser redirects to `pixiv://account/login?code=...`, `fpixiv` intercepts it, exchanges `code` + `code_verifier` at `oauth.secure.pixiv.net/auth/token`, saves the `refresh_token` in the OS keychain (`keyring`), focuses the main window, and emits `"auth-updated"` (auto-closing `AuthModal` and loading the Home feed).
- Manual `refresh_token` / `PHPSESSID` entry and a fallback paste box are also available in `AuthModal.tsx`.

### 4.2 Lean Custom Pixiv API Client (`src-tauri/src/api/mod.rs`, `normalize.rs`)
Built directly on the shared `reqwest::Client` (`app-api.pixiv.net`):
- **Feeds:** Recommended (`/v1/illust/recommended`), Search (`/v1/search/illust` with automatic fallback from `popular_desc` to `date_desc` + client-side bookmark sort for non-Premium accounts), Ranking (`/v1/illust/ranking`), User Bookmarks (`/v1/user/bookmarks/illust`), Related (`/v2/illust/related`), Illust Detail (`/v1/illust/detail`).
- **Bookmarks:** Add/Delete (`/v2/illust/bookmark/add`, `/v1/illust/bookmark/delete`) with optimistic UI updates.
- **Cross-Lingual Tag Autocomplete:** `autocomplete_tags` queries **both** `https://www.pixiv.net/rpc/cps.php?keyword=...&lang=en` (translating English/romanized names like `citlali` → `シトラリ`) and `/v2/search/autocomplete` in parallel via `tokio::join!`.
- **Lazy Comments:** `/v3/illust/comments` is strictly off the critical path, fetched only when opening `CommentsDrawer` (`C`) and cached for 5 minutes in an in-memory `moka` TTL cache.

---

## 5. Boolean Query Engine (`src-tauri/src/query/`)
- **Lexer & Recursive-Descent Parser (`lexer.rs`, `parser.rs`):**
  - Supports parentheses `( ... )`, case-insensitive `AND`/`OR`/`NOT`, `-tag` exclusions, quoted phrases `"..."`, and implicit whitespace `AND`.
  - `extract_server_terms` translates positive branches into Pixiv search syntax (e.g. `(夜蘭 or 申鶴 ) and 行秋` → `(夜蘭 OR 申鶴) 行秋`) while omitting `NOT` subtrees.
- **Lean ID-Only Local Filter (`evaluator.rs`):**
  - `filter_artwork_ids_local` receives minimal `ArtworkFilterMeta` (`id`, `tags`, `width`, `height`, `page_count`, `total_bookmarks`, `is_ai_generated`) and returns `Vec<u64>`, cutting IPC payload size by ~98%.
  - Supports `hide_ai`, `min_bookmarks`, `page_filter` (`all`/`single_page`/`multi_page`), `aspect_ratio` (`all`/`portrait`/`landscape`/`square`), `safety` (`all`/`safe_only`/`r18_only`), `exact_tag_match`, and virtual `ai_generated` tag matching.
- **SQLite Presets (`presets.rs`):** Persists favorite queries in `queries.sqlite` (WAL mode).

---

## 6. Frontend UX & Features (`src/`)
- **Startup Splash (`StartupSplash.tsx`):** Greets with `"Welcome back"` (or `"Welcome"` if logged out), cross-fades to `f(px)` → `f(ast) pixiv` with a real-time progress bar driven by pre-decoding the first 16 home-feed thumbnails.
- **Unified Tabs & Caching (`App.tsx`, `feed.ts`):** `Home` | `Ranking` (custom dark `Dropdown` for `Daily`/`Weekly`/`Monthly`/`Daily R-18`) | `Bookmarks` | `History` (`All Time`/`Past 24 Hours`/`Past Week`/`Past Month`). Tab feeds are cached in a bounded 5-entry `feedCache` for 0ms switching.
- **Search & Tag Builder (`TagBuilder.tsx`):** Cross-lingual autocomplete dropdown, recent search history (`localStorage`), `Latest`/`Popular`/`Oldest` dark `Dropdown`, collapsible local filter bar, and saved presets. Debounced (`180ms`) local filtering prevents keystroke flicker.
- **Virtualized Masonry (`VirtualGrid.tsx`):**
  - `500px` vertical spatial buckets for `O(1)` viewport slicing, `240px` quantized scroll buckets, `1400px` overscan, and `BoundedSet<number>(500)` decode cache.
  - Pre-reserved aspect-ratio boxes (zero CLS), `90ms` hover-intent `Large` preload, top-right `R-18`/`R-18G`/`AI`/`{N}P` badges, circular bookmark heart, and smooth `280ms`-delayed animated bottom-third tag strip.
- **Elevated Lightbox Viewer (`Viewer.tsx`, `PrefetchBar.tsx`, `RelatedPanel.tsx`, `CommentsDrawer.tsx`):**
  - Opens with a `180ms` `viewer-enter` animation over a blurred backdrop (`bg-black/80 backdrop-blur-md`). Clicking above/below the image (not the gaps between side-by-side pages) or pressing `Esc` closes the viewer and restores the exact feed scroll position.
  - **Side-by-Side Horizontal Multi-Page Strip:** Adjacent pages sit side-by-side (`gap-4`) with click-to-focus, debounced horizontal scroll sync, `5`-page DOM windowing (`currentPage ± 2`) to minimize WebKitGTK bitmap RAM, plus Strip mode toggle.
  - **Up Next Queue:** `Middle-click`, `Ctrl+Click`, or `+` on any card queues artworks (`viewerQueue`) and pre-warms `Large`; `Queue (N)` toolbar popover + automatic advance on `ArrowRight`/`D`.
  - **Inline Related Masonry:** Scroll down below the artwork (`1x` zoom) to browse gap-free JS-positioned related artworks, with margin-click dismissal and `Alt+Left` / Mouse Back history stack.
  - **Pan & Zoom:** `Ctrl+Wheel` / double-click / `Space` (`translate3d` + `scale`), `O` (`Original`), `B` (Bookmark), `C` (Comments), `F` (Zen mode), `180ms` key-repeat throttle.
- **Settings & Blacklist (`SettingsModal.tsx`, `blacklist.ts`, `ui.ts`):**
  - **Interface Zoom (`75%–150%`):** Responsive root `rem` scaling (`Ctrl+=` / `Ctrl+-` / `Ctrl+0`) with automatic grid column reflow.
  - **Blacklisted Tags:** Persistent global tag blacklist with cross-lingual autocomplete suggestions.
  - **Nerd Settings:** Collapsible section for Prefetch Concurrency (`2–8`), L2 Disk Limit (`1 / 2 / 5 GiB`), live L1/L2 stats, and manual cache eviction.
- **Native Shell Polish:** Global `contextmenu` suppression (`main.tsx`) and `#0a0a0a` pre-CSS background (`tauri.conf.json`, `index.html`) for zero startup white flash.

---

## 7. Data Models (`src-tauri/src/models.rs`)
Core normalized structs: `Artwork`, `PageUrls`, `Tag`, `SizeTier` (`square_medium`, `medium`, `large`, `original`), `CacheKey`, `CachedImage`, `Comment`, `PaginatedArtworks`, `PaginatedComments`, `AuthStatus`, `SearchParams`.

---

## 8. Project Structure
```text
fpixiv/
├── assets/                     # Brand icons and light/dark wordmarks
├── src-tauri/
│   ├── Cargo.toml              # Tauri v2, reqwest, moka, rusqlite, keyring, deep-link
│   ├── tauri.conf.json         # Window #0a0a0a bg, pximg: CSP, pixiv:// deep-link scheme
│   └── src/
│       ├── lib.rs              # AppState, plugins, pximg:// registration, startup warmup
│       ├── models.rs           # Core data models
│       ├── error.rs            # Unified AppError enum
│       ├── commands.rs         # Tauri IPC commands
│       ├── api/                # auth.rs (keyring + PKCE), normalize.rs, mod.rs
│       ├── cache/              # l1.rs (moka), l2.rs (rusqlite WAL + eviction), mod.rs
│       ├── proxy/              # client.rs (HTTP/2), singleflight.rs, mod.rs (pximg://)
│       ├── prefetch/           # mod.rs (P0-P3 BinaryHeap, Semaphore, CancellationToken)
│       └── query/              # lexer.rs, parser.rs, evaluator.rs, presets.rs, mod.rs
└── src/
    ├── App.tsx
    ├── main.tsx
    ├── index.css
    ├── components/             # AuthModal, CommentsDrawer, Dropdown, PrefetchBar,
    │                           # ProgressiveImage, RelatedPanel, SettingsModal,
    │                           # StartupSplash, TagBuilder, Viewer, VirtualGrid
    ├── stores/                 # auth, blacklist, feed, history, query, types, ui, viewer
    └── utils/                  # artwork.ts, lruSet.ts, pximg.ts
```

---

## 9. Verification
- Frontend: `npm run build` (`tsc --noEmit && vite build`)
- Backend: `cargo check --manifest-path src-tauri/Cargo.toml` and `cargo test --manifest-path src-tauri/Cargo.toml` (**21 unit tests** covering L1/L2 cache & LRU eviction, singleflight deduplication, `pximg://` URI parsing/MIME, OAuth headers/PKCE code extraction, API normalization, boolean query AST/server translation/presets, and `P0–P3` prefetcher windowing & heap ordering).
