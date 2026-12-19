#!/usr/bin/env bash
# Decision 0002/0004: the core crate depends on no UI, network, async or I/O
# crate. Fails, naming the crate, if one shows up anywhere in core's
# normal dependency tree.
set -euo pipefail

root="$(git rev-parse --show-toplevel 2>/dev/null || pwd)"
cd "$root"

forbidden='^(ratatui|ratatui-[a-z-]+|crossterm|termion|termwiz|russh|ratzilla|tokio|async-std|wasm-bindgen|web-sys|js-sys|getrandom)$'
found="$(cargo tree -p root-cause-core -e normal --prefix none --format '{p}' \
  | awk '{print $1}' | sort -u | grep -E "$forbidden" || true)"

if [ -n "$found" ]; then
  echo "root-cause-core must not depend on these crates (decisions 0002 and 0004):" >&2
  echo "$found" | sed 's/^/  /' >&2
  echo "Move the code that needs them into a front-end crate (tui, ssh, web, sim)." >&2
  exit 1
fi
echo "core dependency check: ok"
