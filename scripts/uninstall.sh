#!/usr/bin/env bash
set -euo pipefail

rm -f "${HOME}/.local/bin/oxidescan"
rm -f "${HOME}/.local/share/icons/hicolor/scalable/apps/oxidescan.svg"
rm -f "${HOME}/.local/share/icons/hicolor/256x256/apps/oxidescan.png"
rm -f "${HOME}/.local/share/pixmaps/oxidescan.png"
rm -f "${HOME}/.local/share/applications/oxidescan.desktop"

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "${HOME}/.local/share/applications" || true
fi

echo "OxideScan uninstalled."
