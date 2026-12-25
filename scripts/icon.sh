#!/bin/bash
# Compiles assets/icon/AppIcon.icon (open it in Icon Composer to edit) into the two
# files the app bundle needs. Run it after changing the icon. Needs Xcode.
set -euo pipefail
cd "$(dirname "$0")/../assets/icon"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
xcrun actool AppIcon.icon --compile "$TMP" --app-icon AppIcon \
  --output-partial-info-plist "$TMP/partial.plist" --platform macosx \
  --minimum-deployment-target 12.0 --target-device mac --errors --warnings >"$TMP/log" 2>&1 || { cat "$TMP/log"; exit 1; }
cp "$TMP/AppIcon.icns" "$TMP/Assets.car" .
echo "Built: assets/icon/AppIcon.icns, assets/icon/Assets.car"
