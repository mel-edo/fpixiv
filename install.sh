#!/usr/bin/env bash
set -euo pipefail

# Build and install fpixiv from source on Linux, plus desktop entry for pixiv:// OAuth callbacks.

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PREFIX="${PREFIX:-$HOME/.local}"
BIN_DIR="$PREFIX/bin"
APP_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
ICON_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/128x128/apps"

echo "==> Checking prerequisites..."
need_cmd() {
  if ! command -v "$1" >/dev/null 2>&1; then
    echo "Error: '$1' is required but not installed." >&2
    exit 1
  fi
}

need_cmd cargo
need_cmd npm
need_cmd node

if [ "${SKIP_DEPS:-0}" != "1" ]; then
  if command -v pacman >/dev/null 2>&1; then
    echo "==> Detected Arch/pacman. Ensuring Tauri/WebKitGTK dependencies..."
    sudo pacman -S --needed --noconfirm webkit2gtk-4.1 gtk3 libayatana-appindicator librsvg openssl
  elif command -v apt-get >/dev/null 2>&1; then
    echo "==> Detected Debian/Ubuntu. Ensuring Tauri/WebKitGTK dependencies..."
    sudo apt-get update
    sudo apt-get install -y libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev
  elif command -v dnf >/dev/null 2>&1; then
    echo "==> Detected Fedora/dnf. Ensuring Tauri/WebKitGTK dependencies..."
    sudo dnf install -y webkit2gtk4.1-devel openssl-devel curl wget file libappindicator-gtk3-devel librsvg2-devel
  else
    echo "==> Unknown package manager; assuming webkit2gtk-4.1, gtk3, and openssl dev headers are installed."
  fi
fi

cd "$ROOT_DIR"
echo "==> Installing frontend dependencies..."
npm install

echo "==> Building release binary..."
npm run tauri build -- --no-bundle

BIN_SRC="$ROOT_DIR/src-tauri/target/release/fpixiv"
if [ ! -f "$BIN_SRC" ]; then
  echo "Error: expected release binary at $BIN_SRC" >&2
  exit 1
fi

mkdir -p "$BIN_DIR" "$APP_DIR" "$ICON_DIR"
install -Dm755 "$BIN_SRC" "$BIN_DIR/fpixiv"

if [ -f "$ROOT_DIR/src-tauri/icons/128x128.png" ]; then
  install -Dm644 "$ROOT_DIR/src-tauri/icons/128x128.png" "$ICON_DIR/fpixiv.png"
fi

cat > "$APP_DIR/fpixiv.desktop" <<EOF
[Desktop Entry]
Name=fpixiv
Comment=Fast, lightweight desktop Pixiv artwork viewer
Exec=$BIN_DIR/fpixiv %u
Icon=fpixiv
Type=Application
Categories=Graphics;Viewer;
MimeType=x-scheme-handler/pixiv;
StartupWMClass=fpixiv
EOF

if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$APP_DIR" >/dev/null 2>&1 || true
fi
if command -v xdg-mime >/dev/null 2>&1; then
  xdg-mime default fpixiv.desktop x-scheme-handler/pixiv >/dev/null 2>&1 || true
fi

echo ""
echo "Installed fpixiv to $BIN_DIR/fpixiv"
echo "Desktop entry & pixiv:// handler installed to $APP_DIR/fpixiv.desktop"
case ":$PATH:" in
  *":$BIN_DIR:"*) ;;
  *) echo "Note: add $BIN_DIR to your PATH to run 'fpixiv' directly." ;;
esac
