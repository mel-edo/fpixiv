<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="assets/logo-light.svg">
    <img src="assets/logo-dark.svg" alt="fpixiv" width="420">
  </picture>
</p>

<p align="center">
  <a href="https://github.com/mel-edo/fpixiv/releases"><img src="https://img.shields.io/github/v/release/mel-edo/fpixiv?style=flat-square&color=0096fa&label=release" alt="Release"></a>
  <img src="https://img.shields.io/badge/platform-Linux%20%7C%20macOS%20%7C%20Windows-262626?style=flat-square" alt="Platforms">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-262626?style=flat-square" alt="License"></a>
</p>

# f(ast) pixiv

A fast, lightweight desktop Pixiv artwork viewer built with Tauri, Rust, and SolidJS.

<p align="center">
  <img src="assets/showcase.png" alt="fpixiv interface: explore grid, artwork viewer, and tag search with autocomplete" width="100%">
</p>

## Features
- **Fast loading & caching:** Caches images in memory and on disk, and preloads upcoming pages and adjacent artworks while you browse.
- **Tag search & filters:** Search using `AND`, `OR`, `NOT` (`-tag`), and parentheses, keep persistent filters (Hide AI, Safe Only, aspect ratio, minimum bookmarks), hide blacklisted tags, and get English ↔ Japanese tag suggestions.
- **Clean viewer:** Browse multi-page posts side-by-side or in strip mode, zoom at your cursor, scroll down for related artworks, open comments when you want them, and line up posts in the **Up Next** queue.
- **Original downloads & history:** Save individual pages or entire multi-page posts in original quality, and filter your view history by day, week, or month.

## Shortcuts

### Feed & Global
| Shortcut | Action |
| --- | --- |
| `/` or `Ctrl + K` | Focus search bar |
| `Delete` | Remove highlighted recent search |
| `Ctrl + R` / `Cmd + R` | Clear search & refresh feed |
| `Ctrl + =` / `-` / `0` | UI zoom (`75%–150%`) |
| `Ctrl + Click` / `Middle Click` | Add artwork to **Up Next** queue |

### Viewer
| Shortcut | Action |
| --- | --- |
| `←` / `→` or `A` / `D` | Previous / Next page or artwork |
| `↑` / `↓` | Scroll viewer / related artworks |
| `Space` / Double-click | Toggle Fit / Zoom |
| `Ctrl + Scroll` | Zoom at cursor |
| `O` | Toggle `Original` quality |
| `B` | Bookmark / Unbookmark |
| `C` | Toggle Comments |
| `Alt + ←` / Mouse Back | Previous artwork in history |
| Click tag (`Shift` / `Alt`) | Add tag to search (`AND` / `NOT` / `OR`) |
| `Esc` / Click outside image | Close viewer |

## Installation
Download the latest installer or binary for Linux, macOS, or Windows from the [Releases](../../releases) page.

### Arch Linux (AUR)
```bash
yay -S fpixiv-bin
# or build from source:
yay -S fpixiv
```

## Development

### Prerequisites
- **Rust** (`1.92+`) & **Node.js** (`20+`)
- **Linux:** `webkit2gtk-4.1`, `gtk3`, `librsvg`, and `openssl` development packages

### Run & Build
```bash
npm install
npm run tauri dev
```

Build a release bundle:
```bash
npm run tauri build
```

Run checks & tests:
```bash
npm run build
cargo test --manifest-path src-tauri/Cargo.toml
```

## License
MIT License. See [LICENSE](LICENSE).
