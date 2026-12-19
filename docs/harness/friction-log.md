# Friction Log

Append-only, newest last. One entry per incident, written by the agent that
hit it (the `log-friction` skill uses this format). Keep each entry under ten
lines. Do not fix the harness here; that is `improve-harness`'s job.

Gap kinds: context, capability, domain-ownership, authority, proof,
environment.

<!-- Entry format:
### YYYY-MM-DD: short title
- Task: what you were doing (feature id if any)
- What happened: the concrete problem
- Evidence: command, output excerpt, file, or commit
- Cost: time lost, retries, or wrong work produced; write "claimed done" if
  unfinished work was reported as done (that alone makes improve-harness due)
- Gap: one of the kinds above, and your guess at the earliest owner
- Handled by: (left empty; improve-harness fills in a record id and state)
- Seen again: YYYY-MM-DD, task (one line per recurrence while still open)
-->

### 2026-12-19: verifier subagent not reachable from a cloud thread session
- Task: p0-workspace, before setting `passes` to true
- What happened: CLAUDE.md says to ask the `verifier` subagent, but this
  session (Claude Duet thread in a cloud container) only offers built-in agent
  types; `.claude/agents/verifier.md` is not listed, so it cannot be invoked.
- Evidence: Agent tool types listed: claude, Explore, general-purpose, Plan,
  plugin-dev:*; no `verifier` or `design-reviewer`.
- Cost: none yet; verify steps were run by hand and recorded in progress.md.
- Gap: capability; owner: harness (CLAUDE.md should say what to do when
  repo subagents are unavailable).
- Handled by:

### 2026-12-19: local clippy older than CI clippy
- Task: p0-rng (PR #4)
- What happened: `scripts/check.sh` passed locally on Rust 1.97, but CI
  (latest stable, 1.100) failed on a lint the older clippy does not have.
- Evidence: CI `rust (ubuntu-latest)`: "using `chunks_exact_mut` with a
  constant chunk size" in `crates/core/src/rng.rs`; local `cargo --version`
  was 1.97.0 until `rustup update stable`.
- Cost: one red CI round and a fix commit.
- Gap: environment; owner: harness (no pinned toolchain; CI and agents can
  run different clippy versions).
- Handled by:
