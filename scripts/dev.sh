#!/bin/bash
# Runs the app and restarts it whenever a source file or asset is saved.
# If a build fails, the running app stays open. Ctrl+C stops everything.
set -uo pipefail
cd "$(dirname "$0")/.."

# Separate data folder, so the installed app's data and Keychain entry are never touched.
REAL="$HOME/Library/Application Support/ChessAnalyzer"
export CHESS_REVIEW_DATA_DIR="${CHESS_REVIEW_DATA_DIR:-$HOME/Library/Application Support/ChessAnalyzer-dev}"
mkdir -p "$CHESS_REVIEW_DATA_DIR"
# First run: start with the installed app's usernames and settings.
if [ ! -e "$CHESS_REVIEW_DATA_DIR/config.json" ] && [ -e "$REAL/config.json" ]; then
  cp "$REAL/config.json" "$CHESS_REVIEW_DATA_DIR/config.json"
fi

STAMP="$(mktemp -t chess-review-dev)"
APP_PID=""

stop_app() {
  if [ -n "$APP_PID" ]; then
    kill "$APP_PID" 2>/dev/null
    wait "$APP_PID" 2>/dev/null
    APP_PID=""
  fi
}
trap 'stop_app; rm -f "$STAMP"' EXIT
trap 'exit 0' INT TERM

changed() {
  [ -n "$(find src assets Cargo.toml -type f ! -name '.*' -newer "$STAMP" -print 2>/dev/null | head -1)" ]
}

rebuild() {
  touch "$STAMP" # before building, so a save during the build triggers another one
  echo "[dev] building..."
  local start=$SECONDS
  if cargo build; then
    stop_app
    target/debug/chess_analyzer &
    APP_PID=$!
    echo "[dev] running after $((SECONDS - start))s. Waiting for changes."
  else
    echo "[dev] build failed; waiting for the next save."
  fi
}

rebuild
while true; do
  sleep 0.5
  if changed; then rebuild; fi
done
