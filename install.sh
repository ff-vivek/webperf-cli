#!/usr/bin/env bash
set -euo pipefail

# ============================================================================
# WebPerf Install Script
# Builds and installs the CLI + Flutter macOS app (signed & notarized)
# ============================================================================

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
CLI_DIR="$SCRIPT_DIR"
APP_DIR="$SCRIPT_DIR/webperf_app"
APP_NAME="webperf_app"
APP_BUNDLE="$APP_NAME.app"
INSTALL_DIR="/Applications"
IDENTITY="Developer ID Application: Vivek Yadav (CU3457GT8T)"
TEAM_ID="CU3457GT8T"
BUNDLE_ID="com.webperf.webperfApp"

RED='\033[0;31m'
GREEN='\033[0;32m'
CYAN='\033[0;36m'
YELLOW='\033[1;33m'
DIM='\033[0;90m'
BOLD='\033[1m'
NC='\033[0m'

step() { echo -e "\n${CYAN}==>${NC} ${BOLD}$1${NC}"; }
ok()   { echo -e "  ${GREEN}✓${NC} $1"; }
warn() { echo -e "  ${YELLOW}!${NC} $1"; }
fail() { echo -e "  ${RED}✗${NC} $1"; exit 1; }

# ---------------------------------------------------------------------------
# Parse flags
# ---------------------------------------------------------------------------
SKIP_CLI=false
SKIP_APP=false
SKIP_SIGN=false
SKIP_NOTARIZE=false
CLEAN=false

for arg in "$@"; do
  case "$arg" in
    --skip-cli)       SKIP_CLI=true ;;
    --skip-app)       SKIP_APP=true ;;
    --skip-sign)      SKIP_SIGN=true ;;
    --skip-notarize)  SKIP_NOTARIZE=true ;;
    --clean)          CLEAN=true ;;
    --help|-h)
      echo "Usage: ./install.sh [options]"
      echo ""
      echo "Options:"
      echo "  --skip-cli        Skip building/installing the Rust CLI"
      echo "  --skip-app        Skip building/installing the Flutter app"
      echo "  --skip-sign       Build without code signing"
      echo "  --skip-notarize   Sign but skip notarization"
      echo "  --clean           Clean build artifacts before building"
      echo "  --help            Show this help"
      exit 0
      ;;
    *) fail "Unknown option: $arg (use --help)" ;;
  esac
done

echo -e "${BOLD}${CYAN}"
echo "  ╔══════════════════════════════════════╗"
echo "  ║     WebPerf Installer                ║"
echo "  ╚══════════════════════════════════════╝"
echo -e "${NC}"

# ---------------------------------------------------------------------------
# 1. Build & install CLI
# ---------------------------------------------------------------------------
if [ "$SKIP_CLI" = false ]; then
  step "Building Rust CLI (release)"

  if [ "$CLEAN" = true ]; then
    (cd "$CLI_DIR" && cargo clean 2>/dev/null || true)
    ok "Cleaned cargo build artifacts"
  fi

  (cd "$CLI_DIR" && cargo build --release 2>&1 | tail -3)
  ok "Built webperf CLI"

  step "Installing CLI to ~/.cargo/bin"
  (cd "$CLI_DIR" && cargo install --path . 2>&1 | tail -2)

  CLI_VERSION=$(~/.cargo/bin/webperf --version 2>/dev/null || echo "unknown")
  ok "Installed: $CLI_VERSION"
else
  warn "Skipping CLI build (--skip-cli)"
fi

# ---------------------------------------------------------------------------
# 2. Build Flutter app
# ---------------------------------------------------------------------------
if [ "$SKIP_APP" = false ]; then
  step "Building Flutter macOS app (release)"

  if [ "$CLEAN" = true ]; then
    (cd "$APP_DIR" && flutter clean 2>/dev/null || true)
    ok "Cleaned Flutter build artifacts"
  fi

  (cd "$APP_DIR" && flutter pub get 2>&1 | tail -2)
  ok "Dependencies resolved"

  (cd "$APP_DIR" && flutter build macos --release 2>&1 | tail -3)
  ok "Built $APP_BUNDLE"

  BUILD_APP="$APP_DIR/build/macos/Build/Products/Release/$APP_BUNDLE"
  if [ ! -d "$BUILD_APP" ]; then
    fail "Build output not found: $BUILD_APP"
  fi

  # -------------------------------------------------------------------------
  # 3. Code sign
  # -------------------------------------------------------------------------
  if [ "$SKIP_SIGN" = false ]; then
    step "Signing app with Developer ID"

    # Verify signing identity exists
    if ! security find-identity -v -p codesigning | grep -q "$IDENTITY"; then
      fail "Signing identity not found: $IDENTITY"
    fi

    # Sign all frameworks and dylibs first (deep sign)
    echo -e "  ${DIM}Signing frameworks...${NC}"
    find "$BUILD_APP/Contents/Frameworks" -type f \( -name "*.dylib" -o -name "*.framework" \) -print0 2>/dev/null | \
      while IFS= read -r -d '' lib; do
        codesign --force --sign "$IDENTITY" --timestamp --options runtime "$lib" 2>/dev/null || true
      done

    # Sign nested .app bundles inside Frameworks
    find "$BUILD_APP/Contents/Frameworks" -name "*.app" -print0 2>/dev/null | \
      while IFS= read -r -d '' nested; do
        codesign --force --sign "$IDENTITY" --timestamp --options runtime --deep "$nested" 2>/dev/null || true
      done

    # Sign the main app bundle
    codesign --force --sign "$IDENTITY" \
      --timestamp \
      --options runtime \
      --entitlements "$APP_DIR/macos/Runner/Release.entitlements" \
      --deep \
      "$BUILD_APP"

    # Verify signature
    if codesign --verify --deep --strict "$BUILD_APP" 2>/dev/null; then
      ok "Code signature verified"
    else
      warn "Signature verification had warnings (may still work)"
    fi

    SIGN_INFO=$(codesign -dvv "$BUILD_APP" 2>&1 | grep "Authority=" | head -1 || true)
    ok "Signed: $SIGN_INFO"

    # -----------------------------------------------------------------------
    # 4. Notarize (optional, requires Apple ID credentials in keychain)
    # -----------------------------------------------------------------------
    if [ "$SKIP_NOTARIZE" = false ]; then
      step "Notarizing app with Apple"

      # Check if notarytool credentials are stored
      if xcrun notarytool history --keychain-profile "notarytool-profile" 2>/dev/null | head -1 | grep -q "Successfully"; then
        NOTARIZE_ZIP="/tmp/webperf_app_notarize.zip"
        rm -f "$NOTARIZE_ZIP"

        echo -e "  ${DIM}Creating submission archive...${NC}"
        ditto -c -k --keepParent "$BUILD_APP" "$NOTARIZE_ZIP"

        echo -e "  ${DIM}Submitting to Apple notary service...${NC}"
        SUBMIT_OUT=$(xcrun notarytool submit "$NOTARIZE_ZIP" \
          --keychain-profile "notarytool-profile" \
          --wait 2>&1) || true

        if echo "$SUBMIT_OUT" | grep -q "status: Accepted"; then
          ok "Notarization accepted"

          # Staple the notarization ticket
          xcrun stapler staple "$BUILD_APP" 2>/dev/null
          ok "Notarization ticket stapled"
        else
          warn "Notarization not accepted (app will still work with right-click > Open)"
          echo -e "  ${DIM}$(echo "$SUBMIT_OUT" | grep -i "status:" || echo "Check output above")${NC}"
        fi

        rm -f "$NOTARIZE_ZIP"
      else
        warn "Skipping notarization — no keychain profile found"
        echo -e "  ${DIM}To set up: xcrun notarytool store-credentials \"notarytool-profile\" --apple-id YOUR_ID --team-id $TEAM_ID${NC}"
      fi
    else
      warn "Skipping notarization (--skip-notarize)"
    fi
  else
    warn "Skipping code signing (--skip-sign)"
  fi

  # -------------------------------------------------------------------------
  # 5. Install to /Applications
  # -------------------------------------------------------------------------
  step "Installing to $INSTALL_DIR"

  # Kill running instance
  if pgrep -f "$APP_NAME" > /dev/null 2>&1; then
    echo -e "  ${DIM}Stopping running instance...${NC}"
    pkill -f "$APP_NAME" 2>/dev/null || true
    sleep 1
    ok "Stopped running app"
  fi

  # Remove old installation
  if [ -d "$INSTALL_DIR/$APP_BUNDLE" ]; then
    rm -rf "$INSTALL_DIR/$APP_BUNDLE"
    ok "Removed previous installation"
  fi

  # Copy new build
  cp -R "$BUILD_APP" "$INSTALL_DIR/"
  ok "Installed to $INSTALL_DIR/$APP_BUNDLE"

  # Clear quarantine attribute (prevents "app is damaged" on first launch)
  xattr -cr "$INSTALL_DIR/$APP_BUNDLE" 2>/dev/null || true

  # -------------------------------------------------------------------------
  # 6. Launch
  # -------------------------------------------------------------------------
  step "Launching WebPerf"
  open "$INSTALL_DIR/$APP_BUNDLE"
  ok "App launched"

else
  warn "Skipping app build (--skip-app)"
fi

# ---------------------------------------------------------------------------
# Summary
# ---------------------------------------------------------------------------
echo ""
echo -e "${GREEN}${BOLD}  Installation complete!${NC}"
echo ""
if [ "$SKIP_CLI" = false ]; then
  echo -e "  CLI:  ${CYAN}~/.cargo/bin/webperf${NC}"
fi
if [ "$SKIP_APP" = false ]; then
  echo -e "  App:  ${CYAN}$INSTALL_DIR/$APP_BUNDLE${NC}"
  if [ "$SKIP_SIGN" = false ]; then
    echo -e "  Sign: ${GREEN}Developer ID signed${NC}"
  else
    echo -e "  Sign: ${YELLOW}Unsigned (ad-hoc)${NC}"
  fi
fi
echo ""
