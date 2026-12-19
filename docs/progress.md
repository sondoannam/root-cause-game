# Progress

One entry per session, newest first, five lines at most: what changed, what was
verified and how, what is next.

## 2026-12-19: workspace

- Added the Cargo workspace: `core`, `tui` (binary `root-cause`), `ssh`, `web`,
  `sim`; MSRV 1.89 (russh 0.66 needs it), `unsafe_code` forbidden.
- Verified `p0-workspace` by hand: `cargo build --workspace` ok; `cargo tree -p
  root-cause-core` has no forbidden crate. New `scripts/check-core-deps.sh`
  (in check.sh and CI) fails if one appears; proven by adding crossterm to core.
- Next: prove `p0-ci-rust` on this PR, then `p0-rng` and `p0-determinism-guard`.

## 2026-12-19: harness

- Added the agent harness: AGENTS.md, CLAUDE.md, docs map, decisions 0001 to
  0005, plans and features.json, skills, subagents, hooks, harness self-check.
- Verified: `scripts/check.sh` passes; the harness CI job was green on PR #1.
  Review fixes: typed feature checks, one decision state per record, stable
  friction states, `session-start.sh --strict` fails CI on unusable guidance.
- Owner decision: agents, not the owner, run improve-harness and audit-harness;
  `scripts/harness-status.py` (called by session-start) says when either is due.
- Next: `p0-workspace`.
