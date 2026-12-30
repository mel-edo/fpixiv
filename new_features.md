# fpixiv: New Features and Fixes

## Instructions for the agent

- Before changing behavior, add the timing logs from section 4 and record a baseline.
- Then work through sections 1, 2, 3 and 5 in order. Do **not** implement section 6 or adaptive concurrency.
- One item per commit. After each, run `npm run build`, `cargo check --manifest-path src-tauri/Cargo.toml` and `cargo test --manifest-path src-tauri/Cargo.toml`.
- Add tests for cancellation, shared singleflight waiters, queue priority and the L2 size total.
- The findings in sections 1 and 2 come from reading the code. Verify each one first, and report any that don't hold instead of forcing a change.
- Tick an item only when it works, and list what still needs a manual check in the app.

## 1. Fixes (do first)

- [x] **Cancel in-flight downloads.** The token is checked before a fetch starts, not during `get_or_fetch`, so stale tasks keep their slots.
  - Run each shared fetch in its own task and abort it only when no waiters remain.
  - A cancelled prefetch must never fail a UI request waiting on the same singleflight key.
- [x] **Fix hover preload priority.** It is P3 and FIFO, behind feed thumbnails that are never cancelled.
  - Give hover its own higher priority.
  - Add a cancel command and call it on mouse leave.
- [x] **Acquire the permit before popping the heap**, so a newer P0 can't wait behind an already-popped P3 task.
- [x] **Fix `ProgressiveImage` cleanup.** Use `onCleanup`; Solid ignores a function returned from `createEffect`.
- [x] **Stop grid cards remounting** on append, resize or bookmark. Confirm it happens, then keep a stable object per artwork ID with position held in signals.

## 2. Speed wins

- [x] **Remove the splash minimum** (currently 1.55 s plus the fade), so it leaves as soon as the app is ready.
- [x] **Instant launch.** Save the last feed's JSON, render it immediately, then refresh in the background. Key it to the account and clear it on logout.
- [x] **Keep a running L2 size total** instead of running `SUM(size_bytes)` on every write. Update it on insert, replace and delete.

## 3. Planned features

### Prefetching and network
- [x] **Predictive hover and focus prefetch** (after the fixes in section 1). Hover intent is already 90 ms. Start `large`, plus the next 1–2 pages for multi-page works, and cancel on leave or blur.
- [x] **Viewport-aware demotion.** Cancel P0/P1 work for pages that leave the current ±2 window.
- [x] **L1 warm-up on tab switch.** Promote the top visible thumbnails from L2, falling back to the network.
- [x] **Weighted disk eviction.** Protect `medium` and `large` longer by weighting eviction by size tier.

### UX
- [x] **Up Next strip** showing the next 3–4 queued thumbnails.
- [x] **Related panel as a second masonry**, reusing `VirtualGrid` and progressive images.
- [ ] **Live tag match count** while typing a boolean query, debounced.
- [ ] **Download original.**
  - Serve from cache when the original is already there, otherwise fetch it.
  - Save under `Downloads/fpixiv/`, with one subfolder per artist: `{artist}_{artist_id}/`. If the artist has been renamed, reuse the folder with the matching ID.
  - Name files `{illust_id}_p{page}.{ext}`, and sanitize folder and file names.
  - Support the current page and all pages.
  - Create folders as needed, and never overwrite an existing file.

- [ ] **Page transitions that hide loading.**
  - Start loading and decoding `large` as soon as the page jump is requested.
  - Keep the old page visible for up to about 150 ms. If `large` is ready, cross-fade straight to it with no blur.
  - If it isn't ready by then, fade to blurred `medium` and swap when `large` decodes.
  - Keep the fade short (about 100 ms) so held arrow keys don't pile up transitions.

### Search
- [ ] **Smarter English to Japanese tag suggestions.**
  - Check a local SQLite alias table first.
  - On a miss, request `https://www.pixiv.net/ajax/search/artworks/{term}?lang=en` (term URL-encoded, debounced, cached) and read `body.relatedTags`. Remove duplicates and the typed term.
  - Show the first few as "Related" suggestions. They include unrelated tags, so never substitute one automatically.
  - When one is picked, offer "remember as alias". Only saved aliases expand on Enter, to `(Citlali OR シトラリ)`.
  - Do not rely on `cps.php` or `tagTranslation` for this: neither returned a Japanese match for `Citlali` in testing on 30 Dec 2026.
  - Log request and parse errors, and keep existing autocomplete working if this call fails.

## 4. Measure first

- [x] **Add timing logs:** time-to-sharp and L1/L2/network hit source.
- [ ] **Adaptive concurrency.** Build only if the logs show a fixed limit is holding things back. Start from the current default of 4, within 2–8.

## 5. Spec updates (`spec_sheet.md` to match the code)

- [ ] Default prefetch concurrency is **4** (spec says 6).
- [ ] The all-pages window applies up to **20** pages (spec says 30).
- [ ] Hover intent is **90 ms** (spec says 50 ms).
- [ ] P1 is `n+1`, `n+2`, `n-1` (spec also includes `n+3`).
- [ ] For longer works, P2 is `n+3` to `n+6` (spec says `n+4` to `n+10`).

## 6. Deferred or dropped

- **Persistent L1 across sessions:** revisit after instant launch.
- **HTTP/2 priority hints:** depends on the CDN.
- **Tighter `BoundedSet` eviction:** the sets hold IDs and URLs, not bitmaps.