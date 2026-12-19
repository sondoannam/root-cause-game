# Agent Instructions

Root Cause is a turn-based roguelike that runs in the terminal. You play a debug
process descending a failing production call stack to find the root cause.
The owner (Sơn) sets direction and approves; agents do most of the building.

## Start of every session

1. Run `scripts/session-start.sh` (Claude Code runs it for you on startup).
2. Read `docs/progress.md` (newest entry first) and the active plan in
   `docs/plans/active/`.
3. Pick the highest-priority item in `docs/plans/features.json` whose
   `passes` is `false`, unless the user asked for something else.
4. Run `scripts/check.sh` before changing anything, so you know whether the
   tree was already broken.

## While working

- The repository is the system of record. Product intent lives in
  `docs/product/`, lasting choices in `docs/decisions/`. Find things through
  the map in `docs/README.md`; do not duplicate it here.
- Respect the requested scope. Reading does not authorize editing.
- Work on one feature at a time and leave the tree mergeable.
- Accepted decisions are authority. If a change would contradict one, stop and
  ask; do not silently reinterpret it.
- Never invent commands, results, or policy. Report what you could not run or
  verify, with the evidence you have.
- The core crate must stay deterministic. See `docs/decisions/0004-determinism.md`.

## Definition of done

- `scripts/check.sh` passes, and you ran it yourself in this session.
- The feature's `verify` steps in `features.json` were exercised. Only then set
  `passes` to `true`. Never edit or delete a feature's description or verify
  steps to make it pass; ask the owner instead.
- `docs/progress.md` has a new entry: what changed, what was verified, what is
  next. Keep it to five lines.

## When something gets in your way

If you lose time to missing context, a missing command, an unclear rule, or a
check that proved the wrong thing, add one entry to `docs/harness/friction-log.md`
(the `log-friction` skill does this). Do not patch the harness on the spot.
When session-start says `improve-harness` or `audit-harness` is due, run it
before feature work, in its own pull request; the loop is described in
`docs/harness/README.md`.
