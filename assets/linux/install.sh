#!/bin/sh
# Adds Patzer to the app menu, for this user only. No root needed.
#   ./install.sh            installs or updates
#   ./install.sh --remove   removes the app; games and training stay
set -eu
APP="$HOME/.local/opt/patzer"
DATA="${XDG_DATA_HOME:-$HOME/.local/share}"
MENU="$DATA/applications/patzer.desktop"
ICON="$DATA/icons/hicolor/256x256/apps/patzer.png"
LINK="$HOME/.local/bin/patzer"

rm -rf "$APP"
rm -f "$MENU" "$ICON" "$LINK"
if [ "${1:-}" = "--remove" ]; then
  echo "Patzer is removed. Your data is still in $DATA/Patzer."
  exit 0
fi

cd "$(dirname "$0")"
mkdir -p "$APP" "$(dirname "$MENU")" "$(dirname "$ICON")" "$(dirname "$LINK")"
cp -R patzer fonts "$APP/"
cp patzer.png "$ICON"
sed "s|^Exec=.*|Exec=\"$APP/patzer\"|" patzer.desktop > "$MENU"
ln -s "$APP/patzer" "$LINK"
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$DATA/applications" || true
echo "Patzer is in your app menu now. You can delete this folder."
