#!/usr/bin/env bash
set -euo pipefail
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
stage=$(mktemp -d)
app="$stage/Echofern.app"
contents="$app/Contents"
icons="$stage/Echofern.iconset"
mkdir -p "$contents/MacOS" "$contents/Resources" "$icons" dist
lipo -create target/{aarch64,x86_64}-apple-darwin/release/echofern -output "$contents/MacOS/echofern"
lipo -verify_arch arm64 x86_64 "$contents/MacOS/echofern"
chmod +x "$contents/MacOS/echofern"
for size in 16 32 128 256 512; do
    sips -z "$size" "$size" assets/logo-256.png --out "$icons/icon_${size}x${size}.png" >/dev/null
    sips -z "$((2*size))" "$((2*size))" assets/logo-256.png --out "$icons/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$icons" -o "$contents/Resources/Echofern.icns"
cp -R LICENSE licenses THIRD_PARTY_LICENSES.md "$contents/Resources/"
cat > "$contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>Echofern</string>
<key>CFBundleIdentifier</key><string>io.github.ryan-khan.echofern</string>
<key>CFBundleExecutable</key><string>echofern</string>
<key>CFBundleIconFile</key><string>Echofern.icns</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleVersion</key><string>$version</string>
<key>LSMinimumSystemVersion</key><string>12.0</string>
<key>NSHighResolutionCapable</key><true/>
<key>NSLocalNetworkUsageDescription</key><string>Find playback devices on your network.</string>
</dict></plist>
PLIST
plutil -lint "$contents/Info.plist"
codesign --force --sign - "$app"
codesign --verify --strict --verbose "$app"
ditto -c -k --keepParent "$app" "dist/Echofern-$version-macos-universal.zip"
