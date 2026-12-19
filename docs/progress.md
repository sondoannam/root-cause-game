# Progress

One entry per session, newest first, five lines at most: what changed, what was
verified and how, what is next.

## 2026-12-19: harness

- Added the agent harness: AGENTS.md, CLAUDE.md, docs map, decisions 0001 to
  0005, plans and features.json, skills, subagents, hooks, harness self-check.
- Verified: `scripts/check.sh` passes; the harness CI job was green on PR #1.
  Review fixes: typed feature checks, one decision state per record, stable
  friction states, `session-start.sh --strict` fails CI on unusable guidance.
- Owner decision: agents, not the owner, run improve-harness and audit-harness;
  `scripts/harness-status.py` (called by session-start) says when either is due.
- Next: `p0-workspace`.
