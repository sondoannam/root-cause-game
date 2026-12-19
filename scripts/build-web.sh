#!/usr/bin/env bash
# Builds the browser front end into dist/web (a static site).
# Needs: rustup target add wasm32-unknown-unknown, and wasm-bindgen-cli at the
# same version as the wasm-bindgen crate in Cargo.lock (the script prints the
# install command if it is missing or different).
# Usage: scripts/build-web.sh [--debug]
set -euo pipefail

root="$(git rev-parse --show-toplevel 2>/dev/null || pwd)"
cd "$root"

profile=release
[ "${1:-}" = "--debug" ] && profile=debug
want="$(awk '/^name = "wasm-bindgen"$/{getline; gsub(/version = |"/,""); print; exit}' Cargo.lock)"
have="$(wasm-bindgen --version 2>/dev/null | awk '{print $2}' || true)"
if [ "$have" != "$want" ]; then
  echo "wasm-bindgen-cli $want is needed (found: ${have:-none}):" >&2
  echo "  cargo install wasm-bindgen-cli --version $want --locked" >&2
  exit 1
fi

flag=()
[ "$profile" = release ] && flag=(--release)
cargo build -p root-cause-web --target wasm32-unknown-unknown "${flag[@]}"
rm -rf dist/web
mkdir -p dist/web
wasm-bindgen --target web --no-typescript --out-dir dist/web \
  "target/wasm32-unknown-unknown/$profile/root-cause-web.wasm"
cp crates/web/index.html dist/web/
echo "Built dist/web ($(du -sh dist/web | cut -f1)). Serve it with any static server, e.g.:"
echo "  python3 -m http.server -d dist/web 8080"
