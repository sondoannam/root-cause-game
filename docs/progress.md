# Progress

One entry per session, newest first, five lines at most: what changed, what was
verified and how, what is next.

## 2026-12-19: web walk

- `web` crate: Ratzilla 0.3 DOM backend drives the same `GameView` and keymap
  (ratzilla only on wasm32, so native workspace builds stay light).
- `scripts/build-web.sh` makes `dist/web` (392 KB). New CI job `web` builds
  it and runs `scripts/web-smoke.cjs` in headless Chrome: press `l`, check `@`
  moved, upload screenshots. No browser here (downloads disabled), so the
  screenshot proof comes from CI; `p0-walk-web` flips when that job is green.

## 2026-12-19: SSH walk

- `ssh` crate: russh 0.66 (ring backend), one `Connection` handler and game
  per connection, no login, byte-to-key decoder, host key kept on disk.
- Verified `p0-walk-ssh`: OpenSSH 9.6 `ssh -p 2222` in tmux: game shown,
  moved, resized, `q` closed cleanly; loopback e2e test in CI. Latency via
  `scripts/ssh-latency.py`, 300 keys, release: median 4.0 ms, p95 5.0 ms.

## 2026-12-19: local walk

- Core: `Pos`/`Dir`, `Map` (text maps), `Game::apply(Action) -> Vec<Event>`,
  entities in a slotmap. New `ui` crate (decision 0002 amendment): `GameView`,
  palette with truecolor/256/16 fallback, shared keymap. `tui` runs it.
- Verified `p0-walk-local`: insta snapshots of TestBackend before and after a
  move; real run in tmux 80x24: moved, resized to 50x12 and 30x8, quit clean.
- Next: `p0-walk-ssh`.

## 2026-12-19: RNG and determinism guard

- `core::rng`: four ChaCha8 streams (mapgen, combat, AI, cosmetic) on one key
  from SplitMix64; our own unbiased `below`, `range_inclusive`, `chance`.
- Golden test pins 16 values per stream for seed 42; green on Linux, macOS
  and Windows CI (PR #4), so `p0-rng` passes. Guard proven: HashMap, f64, env::var and
  seed_from_u64 in core each fail clippy citing decision 0004.
- Next: `p0-walk-local`.

## 2026-12-19: workspace

- Added the Cargo workspace: `core`, `tui` (binary `root-cause`), `ssh`, `web`,
  `sim`; MSRV 1.89 (russh 0.66 needs it), `unsafe_code` forbidden.
- Verified `p0-workspace` by hand: `cargo build --workspace` ok; `cargo tree -p
  root-cause-core` has no forbidden crate. New `scripts/check-core-deps.sh`
  (in check.sh and CI) fails if one appears; proven by adding crossterm to core.
- `p0-ci-rust`: all three OS green on PR #2; throwaway PR #3 with a
  `needless_return` failed clippy on all three. Next: `p0-rng`, the guard.

## 2026-12-19: harness

- Added the agent harness: AGENTS.md, CLAUDE.md, docs map, decisions 0001 to
  0005, plans and features.json, skills, subagents, hooks, harness self-check.
- Verified: `scripts/check.sh` passes; the harness CI job was green on PR #1.
  Review fixes: typed feature checks, one decision state per record, stable
  friction states, `session-start.sh --strict` fails CI on unusable guidance.
- Owner decision: agents, not the owner, run improve-harness and audit-harness;
  `scripts/harness-status.py` (called by session-start) says when either is due.
- Next: `p0-workspace`.
