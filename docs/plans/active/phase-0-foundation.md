# Execution Plan: Phase 0, Harness And Foundation

Date: 2026-12-19

## Status

Done, pending merge of PRs #4, #5 and #6

## Outcome

Agents can work in this repository safely and pick up where the last session
stopped; one deterministic core drives a walking `@` in a local terminal, over
SSH, and in a browser.

## Features

`p0-harness`, `p0-workspace`, `p0-ci-rust`, `p0-rng`, `p0-determinism-guard`,
`p0-walk-local`, `p0-walk-ssh`, `p0-walk-web`, `p0-render-budget`.

## Context

- `docs/product/vision.md`, `docs/product/roadmap.md`
- Decisions 0002 (stack), 0004 (determinism), 0005 (harness)

## Scope

In scope:

- The harness and its self-check.
- The Cargo workspace, CI, RNG streams, determinism guard.
- A static map and a walking glyph on three surfaces.

Out of scope:

- Map generation, combat, monsters (phase 1).

## Approach

1. Harness first, in its own pull request, so every later session uses it.
2. Workspace and CI.
3. RNG and the determinism guard together, so the guard has code to protect.
4. Local terminal, then SSH, then web. Stop and report if Ratzilla or russh
   cannot share the core as planned; that would reopen decision 0002.
5. Render budget measurement last, once the renderer exists.

## Risks And Recovery

- Ratzilla is young: prove it in step 4 before building on it.
- russh API churn: pin the version.

## Progress

- [x] Harness (PR #1, merged).
- [x] Workspace and CI (PR #2; clippy-failure proof on throwaway PR #3).
- [x] RNG and determinism guard (PR #4; golden green on all three OS).
- [x] Local walk (`cargo run -p root-cause-tui`).
- [x] SSH walk (`cargo run -p root-cause-ssh`, then `ssh -p 2222 127.0.0.1`).
- [x] Web walk (headless Chrome screenshots: CI run 50468641750 on PR #5).
- [x] Render budget (decision 0007).

## Decisions

- 2026-12-19: Harness lands before any game code so that every code session
  starts from it.

## Validation

- Focused proof: unit and snapshot tests per feature.
- Real-loop proof: manual runs recorded in `docs/progress.md`.
- `scripts/check.sh`.

## Result

All phase 0 features pass. One core drives the walking `@` in a local
terminal, over SSH (5.5 ms median key-to-frame) and in a browser; frame budget
in decision 0007.
