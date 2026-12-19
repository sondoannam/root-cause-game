#!/usr/bin/env bash
# The one command that must pass before a pull request.
# Runs the harness self-check, then the Rust checks once a workspace exists.
set -euo pipefail

root="$(git rev-parse --show-toplevel 2>/dev/null || pwd)"
cd "$root"

echo "== harness self-check =="
python3 scripts/harness-check.py

if [ -f Cargo.toml ]; then
  echo "== cargo fmt =="
  cargo fmt --all -- --check
  echo "== cargo clippy =="
  cargo clippy --workspace --all-targets -- -D warnings
  echo "== cargo test =="
  cargo test --workspace
  echo "== core dependencies =="
  bash scripts/check-core-deps.sh
else
  echo "== rust checks skipped: no Cargo.toml yet (feature p0-workspace) =="
fi

echo "All checks passed."
