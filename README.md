<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="assets/logo-light.svg">
    <img src="assets/logo-dark.svg" alt="fpixiv" width="420">
  </picture>
</p>

<p align="center">
  <a href="https://github.com/mel-edo/fpixiv/releases">
    <img src="https://img.shields.io/github/v/release/mel-edo/fpixiv?style=flat-square&color=0096fa&label=release" alt="Release">
  </a>
  <img src="https://img.shields.io/badge/platform-Linux%20%7C%20macOS%20%7C%20Windows-262626?style=flat-square" alt="Platforms">
  <img src="https://img.shields.io/badge/Tauri-v2-24C8D8?style=flat-square&logo=tauri&logoColor=white" alt="Tauri v2">
  <img src="https://img.shields.io/badge/Rust-backend-DEA584?style=flat-square&logo=rust&logoColor=black" alt="Rust">
  <img src="https://img.shields.io/badge/SolidJS-frontend-2C4F7C?style=flat-square&logo=solid&logoColor=white" alt="SolidJS">
</p>

# f(ast) pixiv

A fast, lightweight desktop Pixiv artwork viewer built with Tauri, Rust, and SolidJS.

## Features
- **Fast loading & caching:** Caches images in memory and on disk, and preloads upcoming pages and adjacent artworks while you browse.
- **Tag search & presets:** Search using `AND`, `OR`, `NOT` (`-tag`), and parentheses, save filter presets, hide blacklisted tags, and get English ↔ Japanese tag suggestions.
- **Clean viewer:** Browse multi-page posts side-by-side or in strip mode, zoom at your cursor, scroll down for related artworks, open comments when you want them, and line up posts in the **Up Next** queue.
- **Original downloads & history:** Save individual pages or entire multi-page posts in original quality, and filter your view history by day, week, or month.

## Shortcuts

### Feed & Global
| Shortcut | Action |
| --- | --- |
| `Ctrl + R` / `Cmd + R` | Refresh feed |
| `Ctrl + =` / `-` / `0` | UI zoom (`75%–150%`) |
| `Ctrl + Click` / `Middle Click` | Add artwork to **Up Next** queue |

### Viewer
| Shortcut | Action |
| --- | --- |
| `←` / `→` or `A` / `D` | Previous / Next page or artwork |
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
