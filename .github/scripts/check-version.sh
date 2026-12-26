#!/bin/bash
# Prints the app version, or fails when CHANGELOG.md, Cargo.toml and Cargo.lock disagree.
#   check-version.sh            prints "VERSION=…" and "DATE=…"
#   check-version.sh --newer    also requires a version above every published release (needs gh)
set -euo pipefail
cd "$(dirname "$0")/../.."

fail() { echo "::error::$1" >&2; exit 1; }

HEADER="$(grep -m 1 '^## \[' CHANGELOG.md || true)"
[[ "$HEADER" =~ ^'## ['([0-9]+\.[0-9]+\.[0-9]+)'] - '([0-9]{4}-[0-9]{2}-[0-9]{2})$ ]] ||
  fail "The top entry of CHANGELOG.md must look like \"## [1.2.3] - 2026-01-31\", found: \"$HEADER\""
VERSION="${BASH_REMATCH[1]}"
DATE="${BASH_REMATCH[2]}"

CARGO="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
LOCK="$(grep -A1 '^name = "chess_analyzer"$' Cargo.lock | sed -n 's/^version = "\(.*\)"/\1/p')"
[ "$CARGO" = "$VERSION" ] || fail "CHANGELOG.md has version $VERSION, but Cargo.toml has $CARGO."
[ "$LOCK" = "$VERSION" ] || fail "CHANGELOG.md has version $VERSION, but Cargo.lock has $LOCK. Run cargo check."

if [ "${1:-}" = "--newer" ]; then
  RELEASES="$(gh release list --limit 1000 --exclude-drafts --json tagName --jq '.[].tagName | ltrimstr("v")')"
  LATEST="$(sort -V <<<"$RELEASES" | tail -1)"
  if [ -n "$LATEST" ]; then
    [ "$VERSION" != "$LATEST" ] && [ "$(printf '%s\n' "$LATEST" "$VERSION" | sort -V | tail -1)" = "$VERSION" ] ||
      fail "Version $VERSION is not newer than the latest release ($LATEST). Add a new entry to CHANGELOG.md and set the same version in Cargo.toml."
  fi
fi

echo "VERSION=$VERSION"
echo "DATE=$DATE"
