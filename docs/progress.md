# Progress

One entry per session, newest first, five lines at most: what changed, what was
verified and how, what is next.

## 2026-12-19: harness

- Added the agent harness: AGENTS.md, CLAUDE.md, docs map, decisions 0001 to
  0005, plans and features.json, skills, subagents, hooks, harness self-check.
- Verified: `python3 scripts/harness-check.py` and `scripts/check.sh` pass
  locally; the session-start hook script runs. CI not yet observed.
- Next: owner reviews the harness pull request; then `p0-workspace`.
