#!/usr/bin/env bash
# Builds dist/NovaLinux-<version>-x86_64.AppImage.
#
# Requirements: Rust toolchain, curl (or wget), and FUSE for the AppImage
# runtime. If FUSE is unavailable, appimagetool is run with
# --appimage-extract-and-run automatically.
set -euo pipefail

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -1)
TOOLS="$ROOT/packaging/tools"
APPDIR="$ROOT/target/appimage/NovaLinux.AppDir"
DIST="$ROOT/dist"
ARCH=x86_64

mkdir -p "$TOOLS" "$DIST" "$APPDIR"

echo "==> Building release binary"
(cd "$ROOT" && cargo build --release -p novahub)

echo "==> Staging AppDir"
rm -rf "$APPDIR"
mkdir -p \
  "$APPDIR/usr/bin" \
  "$APPDIR/usr/share/applications" \
  "$APPDIR/usr/share/icons/hicolor/512x512/apps" \
  "$APPDIR/usr/lib/udev/rules.d"

install -m755 "$ROOT/target/release/novahub" "$APPDIR/usr/bin/novahub"
install -m644 "$ROOT/packaging/novahub.desktop" "$APPDIR/usr/share/applications/novahub.desktop"
install -m644 "$ROOT/packaging/novahub.png" "$APPDIR/usr/share/icons/hicolor/512x512/apps/novahub.png"
install -m644 "$ROOT/packaging/90-novahub.rules" "$APPDIR/usr/lib/udev/rules.d/90-novahub.rules"
install -m755 "$ROOT/packaging/AppRun" "$APPDIR/AppRun"
install -m644 "$ROOT/packaging/novahub.desktop" "$APPDIR/novahub.desktop"
install -m644 "$ROOT/packaging/novahub.png" "$APPDIR/novahub.png"
cp "$ROOT/packaging/novahub.png" "$APPDIR/.DirIcon"
ln -sf novahub.png "$APPDIR/.DirIcon"

TOOL="$TOOLS/appimagetool-$ARCH.AppImage"
if [ ! -x "$TOOL" ]; then
  echo "==> Downloading appimagetool"
  URL="https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-$ARCH.AppImage"
  if command -v curl >/dev/null 2>&1; then
    curl -fL --retry 3 -o "$TOOL" "$URL"
  else
    wget -O "$TOOL" "$URL"
  fi
  chmod +x "$TOOL"
fi

echo "==> Packaging"
OUT="$DIST/NovaLinux-$VERSION-$ARCH.AppImage"
rm -f "$OUT"
if ARCH="$ARCH" "$TOOL" "$APPDIR" "$OUT" 2>/dev/null; then
  :
else
  echo "==> FUSE unavailable, extracting appimagetool"
  ARCH="$ARCH" "$TOOL" --appimage-extract-and-run "$APPDIR" "$OUT"
fi
chmod +x "$OUT"
echo "==> $OUT"
