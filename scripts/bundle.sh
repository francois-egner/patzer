#!/bin/bash
# Builds a release binary and wraps it in "Chess Review.app".
#   SIGN_ID  certificate to sign with (default: "-", a signature only this Mac accepts)
#   OUT      output folder (default: dist)
set -euo pipefail
cd "$(dirname "$0")/.."
SIGN_ID="${SIGN_ID:--}"
OUT="${OUT:-dist}"
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"

# Keep the names of this Mac's folders out of the published binary.
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=/build --remap-path-prefix=$PWD=/src"
# The compiled shaders record their build folder, so that one gets a neutral name too.
BUILD="/private/tmp/chess-review-build"
cargo build --release --target-dir "$BUILD"

APP="$OUT/Chess Review.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources/fonts"
cp "$BUILD/release/chess_analyzer" "$APP/Contents/MacOS/Chess Review"
strip -x "$APP/Contents/MacOS/Chess Review"
cp assets/icon/AppIcon.icns assets/icon/Assets.car "$APP/Contents/Resources/"
# Pixel arcade fonts (Silkscreen, Departure Mono) with their licences.
cp assets/fonts/*.ttf assets/fonts/*.otf assets/fonts/*.txt "$APP/Contents/Resources/fonts/"
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Chess Review</string>
  <key>CFBundleDisplayName</key><string>Chess Review</string>
  <key>CFBundleIdentifier</key><string>de.francois-egner.chessreview</string>
  <key>CFBundleExecutable</key><string>Chess Review</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundleIconName</key><string>AppIcon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.board-games</string>
  <key>LSMinimumSystemVersion</key><string>12.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
xattr -cr "$APP"
if [ "$SIGN_ID" = "-" ]; then
  codesign --force --sign - "$APP"
else
  # Apple's notary service requires the hardened runtime and a trusted timestamp.
  codesign --force --options runtime --timestamp --sign "$SIGN_ID" "$APP"
fi
codesign --verify --strict "$APP"
echo "Built: $APP ($VERSION)"
