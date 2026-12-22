# Execution Plan: Phase 6, Launch

Date: 2026-12-22

## Status

Approved by the owner on 2026-12-22 (all eight features, with the defaults
below), after phase 5 closed. In progress.

## Outcome

Anyone can play with one command, and a first-time player learns the game by
playing it. A short staging floor teaches the basics before depth 1. Tagged
versions build themselves into downloads for Linux, macOS and Windows, with a
Homebrew formula, a Scoop manifest and `cargo install` ready to go, and the
web build ready to host. Players who agree can share a summary of each run,
so balancing can use real deaths, not only the bot's. A short recorded run
shows what the game is.

Nothing here is published by an agent. Tagging a release, publishing a crate,
creating the Homebrew tap, choosing where the web build and the telemetry
collector live: each is the owner's call, made when the work for it is ready.

## Features

| id | What | Verify |
| --- | --- | --- |
| `p6-staging` | Depth 0, "staging": a hand-built floor that teaches by situation. A corridor to walk, a Null Pointer that telegraphs then strikes, a package to pick up and use, something to throw, the stairs. One short line appears only when the player stalls. Offered on the first run, skippable with one key, and on the title as Staging; it is never a daily, scored or in the history | The bot clears staging on every role; a scripted new player who presses nothing but the hinted keys reaches depth 1; skipping goes straight to depth 1; snapshots of each step |
| `p6-first-run` | A first launch that needs no reading: the title opens on New run, a one-line hint says which key to press, staging is offered once, and `--help` and `--version` work on every binary | First-run state saved like the options; `--version` prints the workspace version; help text snapshots |
| `p6-telemetry` | Opt-in run summaries. Off by default; asked once, after the first finished run, in plain words. A summary holds only the rules version, game version, seed code, role, severity, outcome, depth, killer, turns and score: no name, key, path or address. Kept in a local file always; sent only when the player said yes and the build has a collector address | The summary has exactly those fields; nothing is sent while off or with no address; turning it off stops sending at once; the question is asked once |
| `p6-balance` | `root-cause-sim --report FILES` reads history and telemetry files and prints the same report the bot does (win rate per role and level, deaths by depth, top killers), so human runs and bot runs compare side by side | Report from a fixture file matches hand-counted numbers; bot and human reports share one format |
| `p6-release` | A release workflow: pushing a tag `vX.Y.Z` builds `root-cause` and `root-cause-ssh` for Linux (x86_64, arm64), macOS (arm64, x86_64) and Windows (x86_64), with checksums, into a draft GitHub Release. The workspace moves to version 0.1.0 | The workflow runs on a test tag in a dry-run mode and produces every archive; each archive's binary starts and prints its version |
| `p6-packages` | Homebrew formula and Scoop manifest generated from a release's checksums; the crates renamed and described so `cargo install root-cause` works once published | one `cargo publish --dry-run --workspace` passes and lists every crate, checking all crates as one set so a crate can use a sibling that is not on crates.io yet (needs cargo 1.90 or newer, so the release job pins a toolchain at least that new); the formula and manifest are generated from a sample release and pass their linters |
| `p6-web-deploy` | The web build as a static site artifact on every release, ready for the owner's choice of host (GitHub Pages is the default proposal) | The artifact serves and plays in the headless browser smoke test; it loads with no server code |
| `p6-trailer` | A trailer made from replays: `root-cause-sim --cast FILE.rcr` writes an asciinema recording of a replay at a chosen speed and size; the README gets a short recorded run | The cast file is valid asciicast v2 and plays to the replay's end; it is made from a golden replay in CI |

## Context

- Roadmap phase 6 in `docs/product/roadmap.md`: onboarding depth 0, opt-in
  telemetry balancing, GitHub Releases, Homebrew, Scoop, `cargo install`,
  web build, trailer. Fun measure: players finishing depth 0 without
  reading anything.
- Decision 0004 (determinism): staging is a fixed floor, so it can be
  tested exactly; replays make the trailer.
- Phase 5 left two owner decisions open, hosting the SSH server and the
  board's one-try-per-key limit; this phase does not need them.
- Crate names checked on crates.io on 2026-12-22: `root-cause` is free.

## Scope

In scope: the features above, the release machinery, and everything up to
the moment of publishing.

Out of scope: pushing a release tag, publishing to crates.io, creating the
Homebrew tap repository, deploying the web build or a telemetry collector,
and hosting the SSH server. Each needs the owner's accounts or money, and
each gets its own yes when its work is ready. Mods, the folklore expansion
and watching other players live stay in phase 7.

## Design Defaults (owner may change)

- **Staging** is depth 0, before depth 1, about two minutes long, with the
  same look as depth 1. It teaches six things in this order: move, read a
  telegraph and step aside, hit, use a package, throw, take the stairs.
  Death in staging restarts staging at once, without a death screen.
- **Hints** are one line on the status bar, shown only after the player has
  done nothing useful for a few turns, and never twice.
- **Telemetry** is asked once: "Share a summary of each run (no name, no
  key, nothing else) to help balance the game? You can change this in
  Options." Default no. The collector address is empty in every build until
  the owner chooses a host.
- **Release targets:** the five listed above; no 32-bit, no musl at first.
- **Versioning:** 0.1.0 for the first release; the rules version stays
  separate and only changes when a run would play differently.
- **Package names:** `root-cause` for the binary crate on crates.io; the
  library crates keep the `root-cause-` prefix.

## Approach

1. `p6-first-run` (small, and staging builds on it).
2. `p6-staging`.
3. `p6-telemetry`, then `p6-balance` (the report reads what telemetry
   writes).
4. `p6-release`, then `p6-packages` and `p6-web-deploy` (both hang off a
   release).
5. `p6-trailer` last, recorded from the finished game.

## Risks And Recovery

- **Telemetry and privacy:** the summary is small on purpose, and a test
  pins its fields. Nothing leaves the machine without the player's yes and
  an address the owner set. If a field is ever questioned, it comes out.
- **Release builds that only fail on a tag:** the workflow has a dry-run
  mode that runs on demand without publishing, so it is tested before the
  first real tag.
- **Staging that teaches the wrong thing:** the owner's playtest with a
  fresh player is the real check; the bot only proves it can be cleared.
- **macOS runners:** CI's macOS job has often waited too long for a runner
  and been cancelled. Release builds need macOS; the workflow retries the
  build once and otherwise leaves the draft release without the macOS
  archives rather than failing silently.

## Progress

- [x] `p6-first-run`
- [x] `p6-staging`
- [x] `p6-telemetry`
- [x] `p6-balance`
- [ ] `p6-release` (built; the test-tag run waits for the owner)
- [x] `p6-packages`
- [ ] `p6-web-deploy`
- [ ] `p6-trailer`

## Decisions

## Validation

- Unit, snapshot and sim tests per feature; `scripts/check.sh`.
- The release workflow in dry-run mode builds every archive.
- Owner check: a person who has never seen the game plays from a fresh
  install, without reading the README, and reaches depth 1.

## Result

Not started.
