# Documentation Map

Start with the smallest source that answers your question. Code, tests and
commands are the authority on current behavior; these documents hold intent,
decisions and the plan.

## Product

- [`product/vision.md`](product/vision.md): concept, design pillars, what the
  game is and is not.
- [`product/roadmap.md`](product/roadmap.md): phases with exit criteria.
- [`product/bestiary.md`](product/bestiary.md): every bug and the mechanic it
  must express. A bug without a unique mechanic does not ship.
- [`product/scoring.md`](product/scoring.md): how a run scores and how runs
  rank.
- [`product/visual-style.md`](product/visual-style.md): how the game looks,
  per layer, and the readability rules every screen keeps.
- [`product/releasing.md`](product/releasing.md): what the release workflow
  builds and the owner's steps to ship a version.

## Decisions

- [`decisions/`](decisions/README.md): accepted, lasting choices. These are the
  authority agents must not reinterpret.

## Work in flight

- [`plans/features.json`](plans/features.json): the checklist of verifiable
  features. Agents only flip `passes`.
- [`plans/active/`](plans/active/): the current execution plan.
- [`progress.md`](progress.md): one short entry per session, newest first.

## How agents work here

- [`WORKFLOW.md`](WORKFLOW.md): authority, scope, evidence.
- [`harness/README.md`](harness/README.md): how the harness is built and how it
  improves itself.
- [`harness/friction-log.md`](harness/friction-log.md): raw input to that loop.
- [`patterns/encoding-invariants.md`](patterns/encoding-invariants.md): turning
  an accepted rule into a mechanical check.
- [`templates/`](templates/): decision, plan, and harness-improvement templates.

## Commands

- `scripts/session-start.sh`: orientation, read-only.
- `scripts/check.sh`: the one command that must pass before a pull request.
- `scripts/harness-check.py`: validates the harness itself; `check.sh` runs it.
- `scripts/next-features.py`: the next open features by priority.
- `scripts/build-web.sh`: builds the browser version into `dist/web`;
  `scripts/web-smoke.cjs` checks it in headless Chrome (CI job `web`).
- `scripts/ssh-latency.py`: key-to-frame latency of a running SSH server.
- `scripts/check-core-deps.sh`: fails if `core` gains a UI, network or I/O
  dependency; `check.sh` and CI run it.
- `scripts/gallery [OUT] [BASE_REF]`: pictures of fixed game screens as PNG
  (`crates/gallery` plays to them, `scripts/gallery-render.py` draws them;
  needs Pillow). With a base ref it also draws the same screens there, side
  by side, for the before and after in a visual pull request.
