#!/bin/bash
# Builds the file to publish: a signed and notarized disk image other Macs open without a warning.
# One-time setup: see "Notarized build" in README.md.
#   SIGN_ID         certificate name, when there is more than one Developer ID
#   NOTARY_PROFILE  name of the saved notary login (default: chess-review)
set -euo pipefail
cd "$(dirname "$0")/.."
PROFILE="${NOTARY_PROFILE:-chess-review}"

# Check the setup before the long build.
if [ -z "${SIGN_ID:-}" ]; then
  IDS="$(security find-identity -v -p codesigning | sed -n 's/.*"\(Developer ID Application: .*\)"/\1/p' | sort -u)"
  if [ -z "$IDS" ]; then
    echo "No \"Developer ID Application\" certificate on this Mac. See \"Notarized build\" in README.md." >&2
    exit 1
  elif [ "$(echo "$IDS" | wc -l)" -gt 1 ]; then
    printf 'More than one Developer ID. Set SIGN_ID to one of:\n%s\n' "$IDS" >&2
    exit 1
  fi
  SIGN_ID="$IDS"
fi
if ! xcrun notarytool history --keychain-profile "$PROFILE" >/dev/null 2>&1; then
  echo "The notary login \"$PROFILE\" is missing or not accepted. See \"Notarized build\" in README.md." >&2
  exit 1
fi
echo "Signing as: $SIGN_ID"

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
SIGN_ID="$SIGN_ID" OUT="$WORK" ./scripts/bundle.sh
APP="$WORK/Chess Review.app"
VERSION="$(plutil -extract CFBundleShortVersionString raw "$APP/Contents/Info.plist")"
mkdir -p dist
DMG="dist/Chess-Review-$VERSION.dmg"

notarize() {
  xcrun notarytool submit "$1" --keychain-profile "$PROFILE" --wait | tee "$WORK/notary.log"
  if ! grep -q "status: Accepted" "$WORK/notary.log"; then
    ID="$(sed -n 's/^ *id: //p' "$WORK/notary.log" | head -1)"
    xcrun notarytool log "$ID" --keychain-profile "$PROFILE" >&2 || true
    exit 1
  fi
}

# The app gets its own ticket, so it also opens offline once copied out of the disk image.
ditto -c -k --keepParent "$APP" "$WORK/app.zip"
notarize "$WORK/app.zip"
xcrun stapler staple "$APP"

mkdir "$WORK/dmg"
ditto "$APP" "$WORK/dmg/Chess Review.app"
ln -s /Applications "$WORK/dmg/Applications"
hdiutil create -volname "Chess Review" -srcfolder "$WORK/dmg" -format UDZO -ov "$DMG" >/dev/null
codesign --force --timestamp --sign "$SIGN_ID" "$DMG"
notarize "$DMG"
xcrun stapler staple "$DMG"

spctl --assess --type execute --verbose "$APP"
spctl --assess --type open --context context:primary-signature --verbose "$DMG"
echo "Ready to publish: $DMG"
