# 0002 Stack: Rust + Ratatui

Date: 2026-12-19

## Status

Accepted (owner, 2026-12-19). The owner asked that the stack be chosen for fit
with the product, not for familiarity or ease of learning.

## Context

The game is mostly rules: dozens of bugs, items and environment effects that
interact. It must render a colored grid with animation, be deterministic per
seed, run as a native binary, be playable over SSH and on the web, and support
headless simulation of thousands of runs for balancing.

## Decision

Rust, as a Cargo workspace:

- `core`: rules, procgen, AI, RNG; no I/O, no UI dependency.
- `tui`: Ratatui with the crossterm backend.
- `ssh`: russh, one game per connection, a Ratatui backend writing to the
  channel.
- `web`: Ratzilla (Ratatui on WebAssembly).
- `sim`: headless bots for balancing.
- `content`: data files (RON via serde) for bugs, items and vaults.

No ECS framework: entities in a slotmap keyed by id, capability components,
type objects loaded from data, `enum Action` and `enum Event`, an energy
scheduler.

## Alternatives Considered

Weighted score out of 90 against the criteria above:

1. Rust + Ratatui: 81.
2. TypeScript + OpenTUI + rot.js: 62. Strong roguelike library, but the
   renderer is young (0.5.x) and requires Bun; the web build needs a second
   display layer.
3. Go + Bubble Tea: 61. Wish makes SSH nearly free, but Go has no sum types and
   a string-returning View fits an animated grid poorly.
4. C# with SadConsole and GoRogue: renders to its own window, not a real
   terminal.
5. C or Zig with notcurses: excellent rendering, limited Windows support, few
   game libraries.

## Consequences

Positive:

- Exhaustive `match` makes the compiler check every combination of action,
  event and effect.
- One core runs in the terminal, over SSH, on the web, and in the simulator.

Tradeoffs:

- Slower compiles. Mitigation: content in data files, reloadable at runtime.
- Borrow checker friction with shared game state. Mitigation: refer to
  entities by id, route every change through commands and events.
- Ratzilla is young (0.3.x). Phase 0 proves it works before we depend on it.

## Amendments

- 2026-12-19 (agent, `p0-walk-local`): added a sixth crate, `ui`: the shared
  Ratatui widgets, palette and keymap, built on `ratatui` without its
  crossterm feature. `tui`, `ssh` and `web` each keep only their event loop
  and backend, so the screen is written once (this is how the roadmap's
  "web reuses the terminal UI" is met). Ratzilla 0.3.1 uses Ratatui 0.30, the
  same version.
