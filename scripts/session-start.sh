#!/usr/bin/env bash
# Read-only orientation for a fresh agent session. Prints a short summary;
# never changes files. Run by the Claude Code SessionStart hook.
set -u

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
  python3 - <<'PY'
import json
with open("docs/plans/features.json", encoding="utf-8") as fh:
    data = json.load(fh)
todo = sorted((f for f in data["features"] if not f["passes"]), key=lambda f: f["priority"])
done = len(data["features"]) - len(todo)
print(f"Features: {done} passing, {len(todo)} open.")
for f in todo[:3]:
    print(f"  next: {f['id']} (phase {f['phase']}): {f['description']}")
PY
fi

if [ -f docs/harness/friction-log.md ]; then
  open_friction=$(grep -c '^- Handled by: *$' docs/harness/friction-log.md || true)
  echo
  echo "Unhandled friction entries: ${open_friction:-0}"
fi

echo
echo "Before changing anything, run scripts/check.sh."
exit 0
