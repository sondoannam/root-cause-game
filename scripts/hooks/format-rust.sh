#!/usr/bin/env bash
# PostToolUse hook: format a Rust file right after Claude edits or writes it.
# Reads the hook payload on stdin. Never fails the tool call.
set -u

payload="$(cat)"
file="$(printf '%s' "$payload" | python3 -c 'import json,sys; print(json.load(sys.stdin).get("tool_input",{}).get("file_path",""))' 2>/dev/null)"

case "$file" in
  *.rs)
    if command -v rustfmt >/dev/null 2>&1 && [ -f "$file" ]; then
      rustfmt "$file" >/dev/null 2>&1 || true
    fi
    ;;
esac
exit 0
