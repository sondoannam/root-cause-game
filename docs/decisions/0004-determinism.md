# 0004 The Core Is Deterministic

Date: 2026-12-19

## Status

Accepted (owner, 2026-12-19, as part of the architecture in the roadmap)

## Context

Seeds, daily dungeons, replays, leaderboards verified by replay, bug reports
and golden tests all require that the same seed and the same commands produce
the same game, on every platform and every build.

## Decision

In the `core` crate:

1. Randomness comes only from `rand_chacha::ChaCha8Rng`, seeded explicitly,
   with separate streams for map generation, combat, AI, and cosmetic effects.
   `StdRng`, `SmallRng`, `thread_rng` and OS entropy are forbidden. (The Rust
   Rand Book marks `StdRng` and `SmallRng` non-portable.)
2. No sampling of `usize`/`isize` or floats from RNG; sample fixed-width
   integers.
3. No iteration over `HashMap` or `HashSet` in game logic; use `BTreeMap`,
   `BTreeSet` or `IndexMap`.
4. No floating-point arithmetic in rules.
5. No wall-clock time, environment variables or I/O.
6. Animation and UI never draw from a gameplay RNG stream.

A replay is the seed plus the ordered list of commands.

## Consequences

Positive:

- Replays, daily seeds and golden tests are possible.

Tradeoffs:

- Some convenient crates and APIs are off-limits in `core`.

## Follow-Up

- Done (2026-12-19, `p0-determinism-guard`): rules 1, 3, 4 and 5 are encoded
  in `crates/core/clippy.toml` and `scripts/check-core-deps.sh`. Rule 2 is
  met by sampling only through `rng::GameRng`, whose algorithms live in this
  repository (SplitMix64 key expansion, Lemire bounded integers).
