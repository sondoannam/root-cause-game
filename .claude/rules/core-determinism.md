---
paths:
  - "crates/core/**"
---

# Core crate: determinism (decision 0004)

The same seed and the same commands must produce the same game on every
platform and build. In `crates/core`:

- Randomness only from `rand_chacha::ChaCha8Rng` streams passed in explicitly.
  Never `StdRng`, `SmallRng`, `thread_rng`, or OS entropy.
- Sample fixed-width integers; never `usize`, `isize`, or floats from RNG.
- No iteration over `HashMap` or `HashSet`; use `BTreeMap`, `BTreeSet`, or
  `IndexMap`.
- No floats in rules, no clock, no environment, no I/O, no UI types.
- Every state change goes through an `Action` and emits `Event`s; UI,
  animation, and telemetry only read events.
- Refer to entities by id, never by long-lived reference.

The guard: `crates/core/clippy.toml` (disallowed types and methods, each
citing this decision) and `scripts/check-core-deps.sh` (no `rand`,
`getrandom`, UI or I/O crate; no local `allow` of the guard). Draw numbers
only through `rng::GameRng`, which pins its own sampling.

If a task seems to need an exception, stop and ask; decision 0004 is the
authority, not convenience.
