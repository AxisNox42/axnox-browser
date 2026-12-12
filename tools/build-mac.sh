#!/bin/bash
# macOS release build -> out/Lepton_<ver>_universal.app.tar.gz + .dmg (for Craft's -Mac).
# Runs on a Mac (CI: .github/workflows/macos.yml). Universal binary (Apple silicon + Intel),
# ad-hoc signed (no Developer ID: first open needs "Open Anyway" when not installed by Craft).
set -euo pipefail
cd "$(dirname "$0")/.."
ver=$(sed -n 's/^version = "\(.*\)"/\1/p' app/Cargo.toml | head -1)
name="Lepton"
for t in aarch64-apple-darwin x86_64-apple-darwin; do
  cargo build --release -p lepton-app --target "$t"
done
python3 -I tools/notices.py || true

app="target/mac/$name.app"
rm -rf "target/mac"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
lipo -create -output "$app/Contents/MacOS/lepton" \
  target/aarch64-apple-darwin/release/lepton target/x86_64-apple-darwin/release/lepton
[ -f target/release/THIRD-PARTY-NOTICES.txt ] && cp target/release/THIRD-PARTY-NOTICES.txt "$app/Contents/Resources/" || true
# ad blocking: the bundled uBlock Origin Lite rulesets as a WebKit content-blocker list
if [ -f app/extensions/ubol/manifest.json ]; then
  python3 tools/ubol-to-wk.py app/extensions/ubol "$app/Contents/Resources/adblock/rules.json"
  cp app/extensions/ubol/LICENSE.txt "$app/Contents/Resources/adblock/" 2>/dev/null || true
fi

# icon: every iconset size from the 1024 px render
set_dir="target/mac/icon.iconset"
mkdir -p "$set_dir"
for s in 16 32 128 256 512; do
  sips -z $s $s app/icons/icon-1024.png --out "$set_dir/icon_${s}x${s}.png" >/dev/null
  sips -z $((s*2)) $((s*2)) app/icons/icon-1024.png --out "$set_dir/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$set_dir" -o "$app/Contents/Resources/icon.icns"

cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>$name</string>
  <key>CFBundleDisplayName</key><string>$name</string>
  <!-- kept from the AxNox Browser days: macOS remembers the default browser by this id -->
  <key>CFBundleIdentifier</key><string>com.axnox.browser</string>
  <key>CFBundleExecutable</key><string>lepton</string>
  <key>CFBundleIconFile</key><string>icon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$ver</string>
  <key>CFBundleVersion</key><string>$ver</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.productivity</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>CFBundleURLTypes</key>
  <array>
    <dict>
      <key>CFBundleURLName</key><string>Web site URL</string>
      <key>CFBundleURLSchemes</key><array><string>http</string><string>https</string></array>
    </dict>
  </array>
  <key>CFBundleDocumentTypes</key>
  <array>
    <dict>
      <key>CFBundleTypeName</key><string>HTML document</string>
      <key>CFBundleTypeRole</key><string>Viewer</string>
      <key>LSHandlerRank</key><string>Alternate</string>
      <key>LSItemContentTypes</key><array><string>public.html</string><string>public.xhtml</string></array>
    </dict>
  </array>
  <key>NSSupportsAutomaticGraphicsSwitching</key><true/>
</dict>
</plist>
PLIST
codesign --force --deep -s - "$app"
codesign -dv "$app" 2>&1 | head -3

mkdir -p out
tar -czf "out/Lepton_${ver}_universal.app.tar.gz" -C target/mac "$name.app"
dmg_src="target/mac/dmg"
mkdir -p "$dmg_src" && cp -R "$app" "$dmg_src/" && ln -s /Applications "$dmg_src/Applications"
hdiutil create -volname "$name" -srcfolder "$dmg_src" -ov -format UDZO "out/Lepton_${ver}_universal.dmg"
ls -la out
