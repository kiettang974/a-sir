#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
APP_NAME="A-Sir-Rune.app"
OUT_APP="${1:-/Applications/$APP_NAME}"
BIN="$ROOT/target/release/asr-studio"
ICON="$ROOT/app/icons/icon.icns"

echo "Building release binary..."
(cd "$ROOT" && cargo build --release -p asr-studio)

if [[ ! -f "$BIN" ]]; then
  echo "Release binary not found at $BIN" >&2
  exit 1
fi

echo "Bundling $OUT_APP..."
rm -rf "$OUT_APP"
mkdir -p "$OUT_APP/Contents/MacOS" "$OUT_APP/Contents/Resources"

cp "$BIN" "$OUT_APP/Contents/MacOS/asr-studio"
chmod +x "$OUT_APP/Contents/MacOS/asr-studio"

if [[ -f "$ICON" ]]; then
  cp "$ICON" "$OUT_APP/Contents/Resources/icon.icns"
fi

cat > "$OUT_APP/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key>
  <string>vi</string>
  <key>CFBundleDisplayName</key>
  <string>A-Sir (Rune)</string>
  <key>CFBundleExecutable</key>
  <string>asr-studio</string>
  <key>CFBundleIconFile</key>
  <string>icon.icns</string>
  <key>CFBundleIdentifier</key>
  <string>com.asirstudio.rune</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundleName</key>
  <string>A-Sir</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>0.10.0</string>
  <key>CFBundleVersion</key>
  <string>0.10.0</string>
  <key>LSMinimumSystemVersion</key>
  <string>13.0</string>
  <key>NSHighResolutionCapable</key>
  <true/>
  <key>NSMicrophoneUsageDescription</key>
  <string>A-Sir cần quyền truy cập micro để ghi âm và chép lời trực tiếp.</string>
  <key>NSSupportsAutomaticGraphicsSwitching</key>
  <true/>
</dict>
</plist>
PLIST

codesign --force --deep --sign - "$OUT_APP" >/dev/null 2>&1 || true
echo "Done: $OUT_APP"
