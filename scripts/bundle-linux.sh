#!/bin/bash
# Builds a release binary for Linux and packs it as dist/Patzer-<version>-linux-<x64|arm64>.tar.gz.
set -euo pipefail
cd "$(dirname "$0")/.."
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
case "$(uname -m)" in x86_64) ARCH=x64 ;; aarch64) ARCH=arm64 ;; *) ARCH="$(uname -m)" ;; esac
TARGET="${CARGO_TARGET_DIR:-target}/bundle"

# Keep the names of this computer's folders out of the published binary.
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=/build --remap-path-prefix=$PWD=/src"
cargo build --release --locked --target-dir "$TARGET"

OUT="${OUT:-dist}"
APP="$OUT/Patzer"
rm -rf "$APP"
mkdir -p "$APP/fonts"
cp "$TARGET/release/patzer" "$APP/patzer"
strip "$APP/patzer"
# Pixel arcade fonts (Silkscreen, Departure Mono) with their licences.
cp assets/fonts/*.ttf assets/fonts/*.otf assets/fonts/*.txt "$APP/fonts/"
cp assets/linux/patzer.desktop assets/linux/install.sh "$APP/"
cp docs/images/icon.png "$APP/patzer.png"
chmod +x "$APP/install.sh"
tar -C "$OUT" -czf "$OUT/Patzer-$VERSION-linux-$ARCH.tar.gz" Patzer
echo "Built: $OUT/Patzer-$VERSION-linux-$ARCH.tar.gz"
