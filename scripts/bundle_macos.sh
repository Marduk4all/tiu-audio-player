#!/bin/sh
# Baut den Player und packt ihn als macOS-App: dist/TIU Audio Player.app
# Aufruf im Projektordner:  sh scripts/bundle_macos.sh
# Das Symbol kommt aus player/assets/icon.icns (erzeugt aus icon.png; siehe player/assets/make_icon.py).
# Die App ist nur ad hoc signiert (läuft auf diesem Mac). Auf anderen Macs blockiert Gatekeeper sie,
# bis man sie per Rechtsklick > Öffnen freigibt; eine Entwickler-Signatur und Notarisierung sind nicht enthalten.
set -eu
cd "$(dirname "$0")/.."
cargo build --release -p player
APP="dist/TIU Audio Player.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp target/release/TIU-Audio-Player "$APP/Contents/MacOS/TIUAudioPlayer"
cp player/assets/icon.icns "$APP/Contents/Resources/icon.icns"
VERSION=$(grep -m1 '^version' player/Cargo.toml | sed 's/.*"\(.*\)".*/\1/')
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>TIU Audio Player</string>
  <key>CFBundleDisplayName</key><string>TIU Audio Player</string>
  <key>CFBundleIdentifier</key><string>local.tiuaudioplayer</string>
  <key>CFBundleIconFile</key><string>icon</string>
  <key>CFBundleExecutable</key><string>TIUAudioPlayer</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>${VERSION}</string>
  <key>CFBundleVersion</key><string>${VERSION}</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>LSApplicationCategoryType</key><string>public.app-category.music</string>
</dict>
</plist>
PLIST
codesign --force --sign - "$APP" >/dev/null 2>&1 || echo "Hinweis: codesign nicht verfügbar, App bleibt unsigniert"
echo "Fertig: $APP"
