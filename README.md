<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="assets/logo-light.svg">
    <img src="assets/logo-dark.svg" alt="fpixiv" width="420">
  </picture>
</p>

# f(ast) pixiv

A fast, lightweight desktop Pixiv artwork viewer built with **Tauri v2**, **Rust**, and **SolidJS**.

Designed to feel like a native local photo gallery rather than a heavy browser—featuring an in-process HTTP/2 `pximg://` image proxy, two-tier L1/L2 caching, windowed multi-page prefetching, and boolean tag filtering.

## Features
- **Instant Image Pipeline (`pximg://`):** Custom Tauri URI scheme backed by a shared `reqwest` HTTP/2 connection pool, singleflight request deduplication, `moka` L1 RAM cache, and SQLite WAL-indexed L2 disk cache.
- **Instant Launch & Buffered Refresh:** Renders your persisted Home feed immediately on startup while fetching and pre-decoding fresh artworks in the background, ready to crossfade in on click (`New artworks — Click to refresh` or `Ctrl+R`).
- **Windowed Multi-Page Prefetcher (`P0–P3`):** Prioritizes the active page, adjacent pages, and next/previous feed artworks with bounded concurrency, instant cancellation on page jump, and background `Original` quality warming.
- **Boolean Tag Filtering & Cross-Lingual Autocomplete:** Supports `AND`, `OR`, `NOT` (`-tag`), parentheses, case-insensitive operators, SQLite query presets, blacklisted tags, and English ↔ Japanese tag suggestions (including English translations on related tags).
- **Smooth Masonry & Elevated Viewer:** Spatial-bucket virtualized grid with hysteresis overscan, hover tag reveal, FLIP open & fade-out viewer transitions, side-by-side multi-page browsing, cursor-anchored zoom, inline related artworks, lazy-loaded comments, view history, sticky hover-expandable **Up Next** queue, and one-click `Save` / `Save All` with folder toast notifications.
- **Secure Auth:** Browser OAuth PKCE (`pixiv://` deep-link callback) with credentials stored in the OS keychain via `keyring`.

## Keyboard & Mouse Shortcuts

### Global & Grid
| Shortcut | Action |
| --- | --- |
| `Ctrl + R` / `Cmd + R` | Reload active feed (or apply pending Home refresh) |
| `Ctrl + =` / `-` / `0` | Interface zoom (`75%–150%`) |
| `Ctrl + Click` / `Middle Click` | Add artwork to the **Up Next** queue |

### Viewer
| Shortcut | Action |
| --- | --- |
| `←` / `→` or `A` / `D` | Previous / Next page or artwork |
| `Space` / Double-click | Toggle Fit / Zoom |
| `Ctrl + Scroll` | Zoom at cursor |
| `O` | Toggle `Original` lossless quality |
| `B` | Bookmark / Unbookmark |
| `C` | Toggle Comments drawer |
| `Alt + ←` / Mouse Back | Return to previous artwork |
| Click tag (`Shift` / `Alt`) | Append tag to search as `AND` (`NOT` / `OR`) |
| `Esc` / Click outside image | Close viewer |

## Installation

### Linux (Quick Install Script)
Run the included installer to install system dependencies, build the release binary, and register the `pixiv://` desktop handler:
```bash
git clone https://github.com/meledo/fpixiv.git
cd fpixiv
./install.sh
```
*(Set `PREFIX=/usr/local` or `SKIP_DEPS=1` to customize.)*

### Linux (Manual / Packages)
Build native bundles (`.deb`, `.rpm`, `.AppImage`):
```bash
npm install
npm run tauri build
```
Output bundles are written to `src-tauri/target/release/bundle/`.

### macOS
Prerequisites: Xcode Command Line Tools (`xcode-select --install`), Rust, and Node.js (`20+`).
```bash
git clone https://github.com/meledo/fpixiv.git
cd fpixiv
npm install
npm run tauri build
```
Install `src-tauri/target/release/bundle/dmg/*.dmg` (or drag `fpixiv.app` into `/Applications`).

### Windows
Prerequisites: [Microsoft C++ Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/), WebView2 Runtime (pre-installed on Windows 10/11), Rust, and Node.js (`20+`).
```powershell
git clone https://github.com/meledo/fpixiv.git
cd fpixiv
npm install
npm run tauri build
```
Run the generated installer in `src-tauri\target\release\bundle\msi\` or `nsis\`.

## Development

### Prerequisites
- **Rust** (`1.92+`) & **Node.js** (`20+`)
- **Linux:** `webkit2gtk-4.1`, `gtk3`, `librsvg`, and `openssl` development headers

### Run & Test
```bash
npm install
npm run tauri dev
```

Run checks & unit tests:
```bash
npm run build
cargo test --manifest-path src-tauri/Cargo.toml
```
