#!/bin/bash
set -euo pipefail

APP_NAME="WebPerf"
APP_PATH="webperf_app/build/macos/Build/Products/Release/webperf_app.app"
DMG_DIR="dist/dmg"
DMG_NAME="${APP_NAME}-$(grep '^version' Cargo.toml | head -1 | sed 's/.*"\(.*\)"/\1/').dmg"
DMG_PATH="dist/${DMG_NAME}"

if [ ! -d "$APP_PATH" ]; then
  echo "Error: App not found at $APP_PATH"
  echo "Run 'cd webperf_app && flutter build macos --release' first."
  exit 1
fi

mkdir -p dist

# Clean up previous DMG staging
rm -rf "$DMG_DIR"
mkdir -p "$DMG_DIR"

# Copy app bundle
cp -R "$APP_PATH" "$DMG_DIR/${APP_NAME}.app"

# Create Applications symlink
ln -s /Applications "$DMG_DIR/Applications"

# Create DMG
if command -v create-dmg &>/dev/null; then
  create-dmg \
    --volname "$APP_NAME" \
    --volicon "webperf_app/macos/Runner/Assets.xcassets/AppIcon.appiconset/app_icon_512.png" \
    --window-pos 200 120 \
    --window-size 600 400 \
    --icon-size 100 \
    --icon "${APP_NAME}.app" 150 185 \
    --icon "Applications" 450 185 \
    --hide-extension "${APP_NAME}.app" \
    "$DMG_PATH" \
    "$DMG_DIR"
else
  echo "Using hdiutil (install 'create-dmg' for a polished DMG)"
  hdiutil create -volname "$APP_NAME" \
    -srcfolder "$DMG_DIR" \
    -ov -format UDZO \
    "$DMG_PATH"
fi

# Clean up staging
rm -rf "$DMG_DIR"

echo "DMG created: $DMG_PATH"
