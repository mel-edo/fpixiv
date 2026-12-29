# Project Specification: f(ast) pixiv (`fpixiv`)

## 1. Goal & Core Philosophy
Build **f(ast) pixiv** (`fpixiv`), a desktop-first, stripped-down Pixiv artwork viewer engineered for **near-instant perceived load times, 60–120fps scrolling fluidity, and minimal layout/input lag**—feeling like a native local photo gallery rather than a sluggish web browser.

**Non-goals (v1):** Do NOT build novels, FANBOX, pixivision, social feeds, or complex user-profile management. Every architectural decision prioritizes **viewing speed, boolean tag filtering, instant multi-page scrolling, similar-image discovery, and on-demand comments**.

---

## 2. Tech Stack
- **Shell / Desktop Framework:** Tauri v2 (native OS WebView, tiny binary, direct IPC + custom protocol handler).
- **Backend Language:** Rust (Edition 2021+, `tokio` async runtime).
  - **HTTP Client:** `reqwest` with HTTP/2 multiplexing, `rustls-tls`, connection pooling, and gzip/brotli.
  - **Concurrency / Work Queue:** `tokio::sync::Semaphore` + priority queue (`BinaryHeap` or prioritized channels) + `tokio_util::sync::CancellationToken`.
  - **Disk Cache & Metadata:** `rusqlite` (SQLite in WAL mode) for cache index + flat content-addressed files on disk for image blobs, paired with `moka` for the bounded in-memory LRU cache.
  - **Credentials:** `keyring` crate (OS-native keychain/credential manager).
  - **Image Handling:** Direct pass-through via custom Tauri URI scheme (`pximg://`) with proper MIME headers and cache-control (optional `image` crate if local thumbnailing is added later).
  - **Serialization:** `serde` + `serde_json`.
- **Frontend:** SolidJS + TypeScript + Vite + Tailwind CSS (fine-grained reactivity with zero Virtual DOM diffing overhead).
  - **Virtualization:** Custom virtualized masonry/justified grid or `@tanstack/virtual` so only visible viewport items + a small overscan buffer exist in the DOM.
- **Optional Pure-Native Alternative:** Rust + `eframe`/`egui` (or `iced`) with `wgpu` rendering for direct GPU texture upload without a WebView.

---

## 3. Core Architecture & Performance Pipeline

### 3.1 Custom Image Protocol (`pximg://`) & Header Proxy
Pixiv's CDN (`i.pximg.net`) returns `403 Forbidden` without `Referer: https://www.pixiv.net/`.
- The Rust backend exposes a custom Tauri protocol handler:
  `pximg://asset/<tier>/<illust_id>_p<page>.<ext>?url=<encoded_url>`
- All upstream requests to `i.pximg.net` MUST attach:
  - `Referer: https://www.pixiv.net/`
  - Persistent HTTP/2 connection pooling (keep-alive) to avoid repeated TLS handshakes.
  - Standard User-Agent matching the auth mode used.
- The frontend never touches `i.pximg.net` directly.

### 3.2 Two-Tier Caching System
1. **L1 Memory Cache (Hot):**
   - Bounded LRU cache (`moka::future::Cache`, configurable cap, default `512 MB` – `1 GB`) storing compressed image bytes for active feed items and currently open posts.
2. **L2 Disk Cache (Warm):**
   - Local app-data directory storing raw image bytes keyed by `illust_id`, `page_index`, and `size_tier` (`square_medium`, `medium`, `large`, `original`).
   - SQLite index (`cache_entries` table: `key`, `file_path`, `size_bytes`, `last_accessed_at`, `content_type`, `illust_id`).
   - Automatic background LRU eviction task when total disk cache exceeds user-configured limit (default `5 GB`).
   - Lookup order: `L1 Memory -> L2 Disk -> Network (deduplicated)`.
3. **Request Deduplication (Singleflight):**
   - If the UI and the prefetcher request the same image URL simultaneously, only **one** upstream HTTP request is issued; both callers await the same result.

### 3.3 Progressive "Blur-Up" / Instant Swapping
Never display empty boxes or loading spinners when opening a post or scrolling:
1. When feed results return, Pixiv provides `square_medium`, `medium`, `large`, and `original` URLs.
2. When opening any artwork, immediately render the already-cached `medium` thumbnail scaled to the exact viewport aspect ratio at **0ms**.
3. Simultaneously fetch `large` (default viewer quality for speed) or `original` (user toggle / zoom-in trigger).
4. Call `await img.decode()` off the render path before swapping the `src` so the image paints in a single frame with minimal tearing or jank.

### 3.4 Windowed Multi-Image Prefetcher (Solving 10+ Page Posts)
- When a user opens a post with `page_count > 1`, the backend immediately receives the full array of page URLs.
- **Priority Tiers:**
  - `P0 (Critical):` Currently visible page (`page_n`).
  - `P1 (High):` Next 2 pages (`n+1`, `n+2`) and previous 1 page (`n-1`).
  - `P2 (Normal):` Next 3–6 pages (`n+3` .. `n+6`), or remaining pages for posts with `<= 20` pages.
  - `P3 (Low):` Feed thumbnails and related artworks below the fold.
- **Concurrency Limit:** Cap active upstream downloads (default `4` concurrent streams, configurable `2–8`) so prefetching does not starve `P0` requests.
- **Cancellation:** When closing a post or jumping rapidly (e.g., from page 1 to page 12), cancel stale `P1/P2` queued tasks immediately and reprioritize around the new index.
- **Viewing Modes:**
  - **Single-Page Swipe/Keyboard Mode** (Left/Right arrows, instant swap).
  - **Continuous Vertical Strip Mode** (virtualized list with pre-allocated aspect ratios to prevent Cumulative Layout Shift).

---

## 4. Feature Requirements

### 4.1 Authentication & API Integration
- Support Pixiv OAuth refresh token flow (`app-api.pixiv.net`) and/or web session cookie (`PHPSESSID` for `www.pixiv.net/ajax/`).
- Store credentials securely in the OS keychain (`keyring` crate)—no plaintext tokens in config files.
- Provide a clean settings modal / onboarding screen for entering the token or cookie and testing connectivity.
- **Custom Lean API Client:** Implement the minimal set of Pixiv endpoints directly on the shared `reqwest` HTTP/2 client (auth refresh, search, illust details, related, bookmarks, comments) using lean `serde` structs rather than pulling in heavy third-party Pixiv wrapper crates. Existing crates (`libpixiv`, `pixiv3-rs`) may be used purely as reference for endpoint URLs and headers.

### 4.2 Advanced Tag Filtering (AND / OR / NOT Logic)
- **Visual Query Builder + Raw Text Input:**
  - `AND`: space-separated or explicit `AND` (e.g., `landscape sunset`)
  - `OR`: `OR` grouping (e.g., `(cat OR fox)`)
  - `NOT`: `-tag` exclusion (e.g., `-ai_generated -monochrome`)
  - Exact tag matching vs. partial match toggle.
  - Parenthesized grouping with a clean lexer/parser/AST evaluator in Rust.
- **Hybrid Execution (Server + Client-Side):**
  - Translate positive base terms into Pixiv's search API query for fast initial results.
  - Run strict client-side boolean AST evaluation on returned artwork metadata (tags, AI flag, bookmark count, dimensions, aspect ratio, page count, R-18/safe filter).
  - Persist favorite/preset tag queries locally in SQLite.
- **Instant Local Filtering:** Toggle filters (Hide AI-generated, Min Bookmarks, Single-page vs. Multi-page only, Aspect ratio: Portrait/Landscape/Square) over already-loaded results with zero extra API calls.

### 4.3 Artwork Viewer UX
- **Pre-reserved Layout Dimensions:** Always reserve exact image container aspect ratio from API metadata (`width`, `height`) so layout never jumps as images load.
- **Smooth Pan & Zoom:** GPU-accelerated CSS `transform: translate3d(...) scale(...)` (or `wgpu` quad zoom) with cursor-centered mouse-wheel zoom, double-click toggle (100% / Fit), and drag-to-pan.
- **Keyboard-First Navigation:**
  - `ArrowLeft` / `ArrowRight` or `A` / `D`: Previous / Next page (or Prev / Next artwork for single-page posts).
  - `J` / `K` or `ArrowUp` / `ArrowDown`: Scroll vertical strip or jump between artworks.
  - `Space`: Toggle Fit-to-Screen vs. 100% zoom.
  - `F`: Fullscreen / Zen mode (hides all UI chrome).
  - `O`: Upgrade current image to `original` lossless quality.
  - `B`: Bookmark / Unbookmark.
  - `Esc`: Close viewer and return instantly to exact feed scroll position.
  - `C`: Toggle comments drawer
- **Multi-Page Prefetch Indicator:** Minimalist floating page counter (`7 / 18`) + thin prefetch progress bar showing per-page cache status (cached vs. pending).

### 4.4 Similar / Related Images
- When viewing an artwork, lazily query Pixiv's related-artworks endpoint (`illust/related` or AJAX `illust/{id}/recommend/init`).
- Display similar images in a collapsible bottom drawer or right-hand side panel using the same virtualized thumbnail grid.
- Prefetch the top 6–8 related thumbnails in the background (`P3` priority) once the main image settles.
- Clicking a similar artwork pushes it onto a lightweight navigation history stack (`Alt+Left` / mouse Back button returns instantly to the previous artwork with state intact).

### 4.5 Feed & Discovery Views
- Home / Search results (infinite scroll with background next-page fetch at ~75% scroll depth).
- Rankings (Daily / Weekly / Monthly) and User Bookmarks.
- Optional collapsible metadata drawer: Title, Artist (clickable to filter by artist), clickable Tags (click = add as AND, Shift-click = add as NOT, Alt-click = add as OR), Resolution, Bookmark count, and Download button.

### 4.6 Artwork Comments (Lazy-Loaded)
- Comments are **strictly off the critical path**: never fetch them automatically when opening an artwork or during page prefetching.
- Fetch comments only when the user opens the collapsible Comments drawer (keyboard shortcut: `C`) using the Pixiv comments endpoint (`v3/illust/comments` on App API or `ajax/illust/{id}/comments/roots` on Web API).
- Support paginated loading (`next_url` / offset) and render commenter avatars through the existing `pximg://` proxy at `P3` (low) priority.
- Cache fetched comment pages in an in-memory TTL cache (e.g., 5–10 minutes) so toggling the drawer closed and open is instantaneous.
- Support read-only viewing in v1 (posting/replying to comments can be added later as an optional v2 feature).

---

## 5. Data Models (Rust Structs Overview)

```rust
pub struct Artwork {
    pub id: u64,
    pub title: String,
    pub user_id: u64,
    pub user_name: String,
    pub tags: Vec<Tag>,
    pub width: u32,
    pub height: u32,
    pub page_count: u32,
    pub pages: Vec<PageUrls>,
    pub total_bookmarks: u32,
    pub total_view: u32,
    pub is_ai_generated: bool,
    pub is_bookmarked: bool,
    pub create_date: String,
}

pub struct PageUrls {
    pub square_medium: String,
    pub medium: String,
    pub large: String,
    pub original: String,
}

pub struct Tag {
    pub name: String,
    pub translated_name: Option<String>,
}
```

---

## 6. Project Structure
```text
fpixiv/
├── src-tauri/
│   ├── src/
│   │   ├── main.rs
│   │   ├── api/            # Pixiv client, auth/keyring, search, related endpoints
│   │   ├── cache/          # L1 moka LRU, L2 SQLite + disk blobs, eviction worker
│   │   ├── proxy/          # pximg:// protocol handler, HTTP/2 client, singleflight
│   │   ├── prefetch/       # Priority queue (P0-P3), semaphore, cancellation tokens
│   │   ├── query/          # Boolean AND/OR/NOT tag lexer, parser, AST evaluator
│   │   └── commands.rs     # Tauri IPC commands exposed to frontend
│   └── Cargo.toml
└── src/
    ├── components/
    │   ├── VirtualGrid.tsx # Virtualized masonry/justified feed
    │   ├── Viewer.tsx      # Single-page & continuous strip viewer + pan/zoom
    │   ├── PrefetchBar.tsx # Thin visual cache indicator for multi-page posts
    │   ├── TagBuilder.tsx  # Visual + text AND/OR/NOT filter bar
    │   └── RelatedPanel.tsx
    ├── stores/             # SolidJS signals/stores (feed, viewer, settings)
    └── App.tsx
```

---

## 7. Implementation Milestones (For the AI Agent)
1. **Phase 1 (Core Pipeline):** Set up Tauri v2 + Rust HTTP/2 client with `Referer` header, `pximg://` custom protocol, singleflight deduplication, and L1/L2 caching.
2. **Phase 2 (API & Auth):** Implement OS keyring auth storage, Pixiv search/bookmark/related API wrappers, and data normalization.
3. **Phase 3 (Boolean Query Engine):** Build the Rust AND/OR/NOT/parentheses tag parser and client-side AST evaluator with unit tests.
4. **Phase 4 (Virtual Grid & Viewer):** Build the virtualized feed grid with instant `medium` -> `large` progressive decoding and zero-CLS aspect ratio boxes.
5. **Phase 5 (Multi-Page Prefetcher):** Implement the `P0–P3` priority queue with cancellation, keyboard navigation, zoom/pan, and the visual cache progress bar.
6. **Phase 6 (Polish):** Add related images panel, navigation history stack, settings UI (cache limits, concurrency), and performance profiling (aim for smooth 60–120fps scrolling with 500+ items loaded).
