#!/usr/bin/env bash
# Decisions 0002 and 0004, mechanically:
# 1. core depends on no UI, network, async or I/O crate, and not on `rand`
#    or `getrandom` (that rules out StdRng, SmallRng, thread_rng and OS
#    entropy; core uses rand_chacha + rand_core only).
# 2. Nothing in crates/core silences the clippy determinism guard
#    (crates/core/clippy.toml).
# Fails with the reason when either is broken.
set -euo pipefail

root="$(git rev-parse --show-toplevel 2>/dev/null || pwd)"
cd "$root"

forbidden='^(rand|getrandom|ratatui|ratatui-[a-z-]+|crossterm|termion|termwiz|russh|ratzilla|tokio|async-std|wasm-bindgen|web-sys|js-sys)$'
found="$(cargo tree -p root-cause-core -e normal --prefix none --format '{p}' \
  | awk '{print $1}' | sort -u | grep -E "$forbidden" || true)"

if [ -n "$found" ]; then
  echo "root-cause-core must not depend on these crates (decisions 0002 and 0004):" >&2
  echo "$found" | sed 's/^/  /' >&2
  echo "Move the code that needs them into a front-end crate (tui, ssh, web, sim)." >&2
  exit 1
fi
allows="$(grep -rnE 'allow\(clippy::(disallowed_types|disallowed_methods|disallowed_macros)' crates/core || true)"
if [ -n "$allows" ]; then
  echo "crates/core silences the determinism guard (decision 0004):" >&2
  echo "$allows" | sed 's/^/  /' >&2
  echo "If the rule truly needs an exception, ask the owner; do not allow it locally." >&2
  exit 1
fi
echo "core dependency check: ok"
