#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

BIN_DIR="${HOME}/.local/bin"
ICON_DIR="${HOME}/.local/share/icons/hicolor/256x256/apps"
PIXMAP_DIR="${HOME}/.local/share/pixmaps"
APP_DIR="${HOME}/.local/share/applications"

if [ -x "${SCRIPT_DIR}/oxidescan" ] && [ -f "${SCRIPT_DIR}/assets/logo.png" ]; then
    echo "==> Using prebuilt OxideScan binary..."
    BINARY_PATH="${SCRIPT_DIR}/oxidescan"
    LOGO_PATH="${SCRIPT_DIR}/assets/logo.png"
else
    REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
    echo "==> Building OxideScan (release)..."
    cd "${REPO_ROOT}"
    cargo build --release
    BINARY_PATH="${REPO_ROOT}/target/release/oxidescan"
    LOGO_PATH="${REPO_ROOT}/assets/logo.png"
fi

echo "==> Installing binary to ${BIN_DIR}/oxidescan..."
mkdir -p "${BIN_DIR}" "${ICON_DIR}" "${PIXMAP_DIR}" "${APP_DIR}"
install -m 755 "${BINARY_PATH}" "${BIN_DIR}/oxidescan"

echo "==> Installing official application icon..."
# Remove any legacy SVG icon that could override the PNG in GNOME/GTK icon themes
rm -f "${HOME}/.local/share/icons/hicolor/scalable/apps/oxidescan.svg"
install -m 644 "${LOGO_PATH}" "${ICON_DIR}/oxidescan.png"
install -m 644 "${LOGO_PATH}" "${PIXMAP_DIR}/oxidescan.png"

echo "==> Creating desktop entry at ${APP_DIR}/oxidescan.desktop..."
cat > "${APP_DIR}/oxidescan.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=OxideScan
GenericName=Memory Scanner & Editor
Comment=High-performance native Linux memory scanner and editor written in Rust
Exec=${BIN_DIR}/oxidescan
Icon=${ICON_DIR}/oxidescan.png
Terminal=false
Categories=Development;Debugger;Utility;
Keywords=memory;scanner;debugger;forensics;rust;
StartupWMClass=oxidescan
EOF

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "${APP_DIR}" || true
fi
touch "${HOME}/.local/share/icons/hicolor" || true
if [ -f "${HOME}/.local/share/icons/hicolor/index.theme" ] && command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t "${HOME}/.local/share/icons/hicolor" || true
fi

echo ""
echo "OxideScan installed successfully!"
echo "Ensure ${BIN_DIR} is in your PATH, then launch 'OxideScan' from your app launcher or terminal."
echo ""
echo "Optional (recommended for scanning native Linux apps) — grant non-root memory inspection permission:"
echo "  sudo setcap cap_sys_ptrace+ep ${BIN_DIR}/oxidescan"
