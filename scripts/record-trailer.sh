#!/usr/bin/env bash
# Records the README's trailer (feature p6-trailer) from a golden replay:
#   scripts/record-trailer.sh
# Writes docs/media/trailer.cast; play it with `asciinema play` or any
# asciicast v2 player. Record again after the look changes; a rules change
# re-records the golden replays first (crates/sim/golden/README.md).
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
# Into a file beside it first, so a failed recording leaves the old one.
tmp=$(mktemp docs/media/trailer.cast.XXXXXX)
trap 'rm -f "$tmp"' EXIT
cargo run -q --release --locked -p root-cause-sim -- \
  --cast crates/sim/golden/0000-0003-sre.rcr --size 80x24 --speed 25 \
  > "$tmp"
mv "$tmp" docs/media/trailer.cast
echo "wrote docs/media/trailer.cast ($(du -h docs/media/trailer.cast | cut -f1))"
