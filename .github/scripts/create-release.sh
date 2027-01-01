#!/bin/bash
# Creates the GitHub release of the current version and attaches the given files.
# The app reads these notes and looks for these file names to update itself (src/update.rs).
# The notes are all CHANGELOG.md entries since the release before it. An existing release stays as it is.
#   create-release.sh FILE...
#   DRY_RUN=1  only prints the notes
set -euo pipefail
cd "$(dirname "$0")/../.."

INFO="$(.github/scripts/check-version.sh)"
VERSION="$(sed -n 's/^VERSION=//p' <<<"$INFO")"
DATE="$(sed -n 's/^DATE=//p' <<<"$INFO")"
TAG="v$VERSION"
URL="https://github.com/$GITHUB_REPOSITORY"

# A failed request must stop here, not look like "no releases yet".
RELEASES="$(gh release list --limit 1000 --exclude-drafts --json tagName --jq '.[].tagName | ltrimstr("v")')"
if grep -Fxq "$VERSION" <<<"$RELEASES"; then
  echo "::notice::Release $TAG already exists. A new version in CHANGELOG.md and Cargo.toml creates the next one."
  exit 0
fi
# The newest release below this version.
PREVIOUS="$(printf '%s\n%s\n' "$RELEASES" "$VERSION" | sed '/^$/d' | sort -V | grep -Fx -B1 "$VERSION" | grep -Fxv "$VERSION" || true)"

NOTES="$(mktemp)"
{
  node .github/scripts/parse-changelog.js "$VERSION" "${PREVIOUS:-0.0.0}"
  cat <<TXT

## Download

**Mac** (macOS 12 or newer, Apple silicon): get \`Patzer-$VERSION-macos-arm64.dmg\`, open it and drag **Patzer** onto Applications.

- The app is not notarized by Apple. Right-click it and pick **Open** the first time, or allow it in System Settings → Privacy & Security.

**Windows** (Windows 10 or 11, 64-bit): get \`Patzer-$VERSION-windows-x64.zip\`, choose **Extract All** and start **Patzer.exe** in the new folder.

- The app is not signed. If SmartScreen stops it, choose **More info → Run anyway**.

**Linux** (64-bit Intel or AMD, a graphics driver with Vulkan): get \`Patzer-$VERSION-linux-x64.tar.gz\`, unpack it and run \`./install.sh\` in the new folder. Patzer is then in your app menu.

Reviews need Stockfish. If it is missing, Patzer shows a button that installs it.

---

TXT
  if [ -n "$PREVIOUS" ]; then
    echo "[All code changes since v$PREVIOUS]($URL/compare/v$PREVIOUS...$TAG) · [Full changelog]($URL/blob/$TAG/CHANGELOG.md)"
  else
    echo "[Full changelog]($URL/blob/$TAG/CHANGELOG.md)"
  fi
} > "$NOTES"

if [ -n "${DRY_RUN:-}" ]; then
  cat "$NOTES"
  exit 0
fi
for f in "$@"; do [ -f "$f" ] || { echo "::error::Missing file: $f" >&2; exit 1; }; done
gh release create "$TAG" "$@" --target "$GITHUB_SHA" --title "$VERSION - $DATE" --notes-file "$NOTES"
