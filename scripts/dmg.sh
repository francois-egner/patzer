#!/bin/bash
# Packs "Patzer.app" into a disk image with a shortcut to Applications, to drag the app onto.
# Run scripts/bundle.sh first.
#   OUT  folder with the app; the image is written there too (default: dist)
set -euo pipefail
cd "$(dirname "$0")/.."
OUT="${OUT:-dist}"
APP="$OUT/Patzer.app"
[ -d "$APP" ] || { echo "No $APP: run scripts/bundle.sh first." >&2; exit 1; }
VERSION="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$APP/Contents/Info.plist")"
DMG="$OUT/Patzer-$VERSION-macos-arm64.dmg"

STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT
ditto "$APP" "$STAGE/Patzer.app"
ln -s /Applications "$STAGE/Applications"

# hdiutil sometimes reports "Resource busy" on a busy machine, such as a CI runner.
for try in 1 2 3; do
  hdiutil create -volname Patzer -srcfolder "$STAGE" -fs HFS+ -format UDZO -ov -quiet "$DMG" && break
  [ "$try" -lt 3 ] || exit 1
  sleep 5
done
hdiutil verify -quiet "$DMG"
echo "Built: $DMG"
