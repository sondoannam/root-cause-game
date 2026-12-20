# Execution Plan: Phase 3, Game Feel

Date: 2026-12-19

## Status

Built (all seven features, PRs #23 to #29). Waiting on the owner playtest
in Validation.

## Outcome

The same game, but it feels good in the hands: hits land with a flash, thrown
packages fly, fire flickers and glows, and the boring parts (walking explored
corridors, finding the stairs again) take one key. Players who need it can
turn motion down and pick a palette they can read.

## Features

| id | What | Verify |
| --- | --- | --- |
| `p3-animation-layer` | A frame clock and effect queue in `ui`, fed by core events; 30 fps locally and in the browser, 20 over SSH; a key press applies at once and skips effects in flight | Unit tests: effects expire, input skips them, frame cap holds; bytes per frame over SSH under 8 KB in a test; the render bench runs in CI |
| `p3-juice` | Hit flash on whoever is hit, the `@` flashing when hurt, thrown items and packages flying along their line, a NullPointer's blink trail, kill and burst particles, fire flicker, a short border pulse instead of full-screen tint over SSH | One snapshot per effect at a fixed frame; effects draw from the cosmetic stream only, so the same seed plays the same with effects on or off |
| `p3-lighting` | Colored light: fire glows orange around it, the player's light fades with distance, each depth a slightly different ambient tint; 16-color terminals keep today's look | Snapshots in truecolor and 16 colors; light never changes what is visible, only how it is drawn |
| `p3-auto-explore` | `x` walks to the nearest unexplored tile; `>` off the stairs walks to known stairs; both stop when a bug comes into sight, something is heard, an item is seen or the player is hurt | Tests for each stop condition; the bot uses auto-explore and still wins as often |
| `p3-inspect-mouse` | `;` look mode with a cursor that describes the tile, item or bug (its plan in words); mouse hover does the same and a click walks there, in the terminal, over SSH and on the web | Tests on the description text; mouse events decoded the same on all three surfaces |
| `p3-keybinds` | A `?` help screen listing every key; keys rebindable from a config file (terminal) or saved settings (web), with conflicts refused | Config round-trip test; a conflicting binding is rejected with a message |
| `p3-accessibility` | An options screen (`o`): reduced motion (no flashes or shake), animation speed, and color-blind-safe palettes; choices remembered | Snapshot per palette; reduced motion turns every effect into its static form; options persist |

## Context

- Roadmap phase 3 ("Game feel"): animation layer, juice, colored light,
  auto-explore, travel, mouse, inspect, keybinds, accessibility options.
- Decision 0007: frame budget (30/20 fps, 4 ms CPU, 8 KB per SSH frame,
  input never waits). Decision 0006: shared `ui` crate, input through
  `Key`/`Command`. Decision 0004: effects may only use the cosmetic stream.
- Pillar "respect the player's time": no effect ever delays a turn.

## Scope

In scope: the features above, on all three surfaces.

Out of scope: new rules or content (phase 4), sound, daily seeds and
sharing (phase 5).

## Approach

One pull request per feature, each playable, in this order: animation layer,
juice, lighting, auto-explore and travel, inspect and mouse, keybinds and
help, accessibility options.

## Design Defaults (owner may change)

- Keys: `x` auto-explore, `>` travels to known stairs when not standing on
  them, `;` look, `?` help, `o` options.
- Effects last 100 to 250 ms; a hit flash is two frames; nothing shakes the
  whole screen over SSH.
- Reduced motion is off by default; the palette defaults to the one the
  terminal supports, with a deuteranopia-safe and a high-contrast choice.

## Risks And Recovery

- Animation slows the pace: input always skips effects, and the playtest
  compares runs with effects on and off.
- SSH bandwidth: effects check the byte budget and fall back to their static
  form when over it.
- Windows Terminal cost was never measured (decision 0007): re-run the bench
  there when the animation layer lands, if a Windows machine is at hand.

## Progress

- [x] Owner approves the feature list (2026-12-20).
- [x] Animation layer: `ui::fx` (effect queue, frame rates, still motion),
  hit flash, timer redraws on all three surfaces, bench `--check` in CI.
- [x] Juice: flights, trails, bursts, fire flicker, @ blink, hurt tint or
  edge pulse; a throw's results wait until it lands.
- [x] Lighting: banded player light, fire glow, depth tint; 16 colors as
  before.
- [x] Auto-explore and travel: `x`, `>` to seen stairs; stops on a bug or
  item in sight or a hit. Nothing in the core tells the player what they
  hear, so "something is heard" is covered by a waking bug coming into sight.
  The exploring bot wins 39/100 against 78/100 for the whole-map bot: it has
  to find the stairs and meets more bugs on the way.
- [x] Inspect and mouse: `;` look, hover description, click to walk or hit;
  terminal, SSH (SGR reports) and browser.
- [x] Keybinds and help: `?` screen rebinds in game on every surface; keys
  file for the terminal, local storage in the browser, per session over SSH.
- [x] Accessibility options: `o` screen for motion, speed and colors; saved
  like the keys. Reduced motion keeps a hit's mark, still, until the next
  key; flights, trails, bursts, tints and flicker are left out, since their
  results stay on the map and in the log.

## Validation

- Unit and snapshot tests per step; `scripts/check.sh`; bot sims over 100
  seeds.
- Owner playtest: the same seed with effects on and off; time from death to a
  new run.

## Result

All seven features built and verified by their tests (PRs #23 to #29), on
the terminal, over SSH and in the browser. Render budget holds on main: a hit
flash is 60 bytes and 0.05 ms, the local hurt tint 4.4 KB, the SSH pulse 650
bytes, one move 1.5 KB. The whole-map bot still wins 78 of 100 runs (no rules
changed); the exploring bot wins 39, with 0 stuck. Open: the owner playtest
(same seed with effects on and off, time from death to a new run), and the
Windows Terminal render cost, still unmeasured.
