#!/bin/sh
# Construit dist/SyncFiles.app : un double-clic lance SyncFiles en arrière-plan,
# sans Terminal ni icône dans le Dock, et ouvre l'interface dans le navigateur.
set -e
cd "$(dirname "$0")/.."

# BIN permet de fournir un binaire déjà compilé (ex. universel, en CI).
if [ -z "$BIN" ]; then
  cargo build --release
  BIN=target/release/syncfiles
fi

APP=dist/SyncFiles.app
VERSION=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN" "$APP/Contents/MacOS/syncfiles"

# Icône : rendu du SVG puis déclinaison aux tailles attendues par macOS.
TMP=$(mktemp -d)
if qlmanage -t -s 1024 -o "$TMP" assets/icon.svg >/dev/null 2>&1 && [ -f "$TMP/icon.svg.png" ]; then
  ICONSET="$TMP/SyncFiles.iconset"
  mkdir -p "$ICONSET"
  for size in 16 32 128 256 512; do
    sips -z $size $size "$TMP/icon.svg.png" --out "$ICONSET/icon_${size}x${size}.png" >/dev/null
    sips -z $((size * 2)) $((size * 2)) "$TMP/icon.svg.png" --out "$ICONSET/icon_${size}x${size}@2x.png" >/dev/null
  done
  iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/SyncFiles.icns"
else
  echo "Icône non générée (qlmanage indisponible) : l'app utilisera l'icône par défaut."
fi
rm -rf "$TMP"

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>SyncFiles</string>
    <key>CFBundleDisplayName</key><string>SyncFiles</string>
    <key>CFBundleIdentifier</key><string>fr.syncfiles.app</string>
    <key>CFBundleExecutable</key><string>syncfiles</string>
    <key>CFBundleIconFile</key><string>SyncFiles</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$VERSION</string>
    <key>CFBundleVersion</key><string>$VERSION</string>
    <key>LSMinimumSystemVersion</key><string>11.0</string>
    <key>LSUIElement</key><true/>
    <key>NSLocalNetworkUsageDescription</key><string>SyncFiles cherche vos autres machines sur le réseau local pour synchroniser vos dossiers.</string>
    <key>NSBonjourServices</key><array><string>_syncfiles._tcp</string></array>
</dict>
</plist>
PLIST

codesign --force --deep --sign - "$APP" >/dev/null 2>&1 || true
echo "Prêt : $APP"
