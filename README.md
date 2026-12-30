<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="assets/logo-light.svg">
    <img src="assets/logo-dark.svg" alt="fpixiv" width="420">
  </picture>
</p>

# f(ast) pixiv (`fpixiv`)

A fast, lightweight desktop Pixiv artwork viewer built with **Tauri v2**, **Rust**, and **SolidJS**.

Designed to feel like a native local photo gallery rather than a heavy browser—featuring an in-process HTTP/2 `pximg://` image proxy, two-tier L1/L2 caching, windowed multi-page prefetching, and boolean tag filtering.

## Features
- **Instant Image Pipeline (`pximg://`):** Custom Tauri URI scheme backed by a shared `reqwest` HTTP/2 connection pool, singleflight request deduplication, `moka` L1 RAM cache, and SQLite WAL-indexed L2 disk cache.
- **Windowed Multi-Page Prefetcher (`P0–P3`):** Prioritizes the active page and adjacent pages with bounded concurrency, instant cancellation on page jump, and background `Original` quality warming.
- **Boolean Tag Filtering & Cross-Lingual Autocomplete:** Supports `AND`, `OR`, `NOT` (`-tag`), parentheses, case-insensitive operators, SQLite query presets, and English ↔ Japanese tag suggestions.
- **Smooth Masonry & Elevated Viewer:** Spatial-bucket virtualized feed, zero-CLS aspect-ratio boxes, side-by-side multi-page browsing, pan/zoom, inline related artworks, lazy-loaded comments, tag blacklist, and view history.
- **Secure Auth:** Browser OAuth PKCE (`pixiv://` deep-link callback) with credentials stored in the OS keychain via `keyring`.

## Keyboard Shortcuts (Viewer)
| Key | Action |
| --- | --- |
| `←` / `→` or `A` / `D` | Previous / Next page or artwork |
| `Space` / Double-click | Toggle Fit / Zoom |
| `O` | Toggle `Original` lossless quality |
| `B` | Bookmark / Unbookmark |
| `C` | Toggle Comments drawer |
| `F` | Toggle Zen mode |
| `Alt + ←` / Mouse Back | Return to previous artwork |
| `Ctrl + =` / `-` / `0` | Interface zoom (`75%–150%`) |
| `Esc` | Close viewer / modal |

## Development

### Prerequisites
- **Rust** (`1.92+`) & **Node.js** (`20+`)
- **Linux:** `webkit2gtk-4.1` and `gtk+-3.0` development headers

### Run & Build
```bash
npm install
npm run tauri dev
```

To build a release binary:
```bash
npm run tauri build
```

To run tests:
```bash
npm run build
cargo test --manifest-path src-tauri/Cargo.toml
```
