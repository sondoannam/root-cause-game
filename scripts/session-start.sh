#!/usr/bin/env bash
# Read-only orientation for a fresh agent session. Prints a short summary;
# never changes files. Run by the Claude Code SessionStart hook.
# Pass --strict (as CI does) to exit non-zero when guidance cannot be produced.
set -u

strict=0
[ "${1:-}" = "--strict" ] && strict=1
status=0

root="${CLAUDE_PROJECT_DIR:-$(git rev-parse --show-toplevel 2>/dev/null || pwd)}"
cd "$root" || exit 0

echo "== Root Cause: session start =="
echo "Branch: $(git branch --show-current 2>/dev/null || echo unknown)"
if [ -n "$(git status --porcelain 2>/dev/null)" ]; then
  echo "Working tree: has uncommitted changes (preserve them)"
fi

echo
echo "Recent commits:"
git log --oneline -5 2>/dev/null || echo "  (no commits yet)"

echo
echo "Latest progress entry:"
if [ -f docs/progress.md ]; then
  awk '/^## /{n++} n==1{print "  " $0} n==2{exit}' docs/progress.md
fi

echo
echo "Active plans:"
found=0
for f in docs/plans/active/*.md; do
  [ -e "$f" ] || continue
  [ "$(basename "$f")" = "README.md" ] && continue
  echo "  $f"
  found=1
done
[ "$found" = 0 ] && echo "  (none)"

if command -v python3 >/dev/null 2>&1 && [ -f docs/plans/features.json ]; then
  echo
  if ! python3 scripts/next-features.py; then
    status=1
  fi
fi

if [ -f docs/harness/friction-log.md ]; then
  open_friction=$(grep -cE '^- Handled by: *(.*\(removed\))? *$' docs/harness/friction-log.md || true)
  pending_friction=$(grep -cE '^- Handled by: .*\(pending rerun\)' docs/harness/friction-log.md || true)
  echo
  echo "Friction entries: ${open_friction:-0} open, ${pending_friction:-0} pending a fresh rerun"
fi

echo
echo "Before changing anything, run scripts/check.sh."
if [ "$strict" = 1 ]; then
  exit "$status"
fi
exit 0
