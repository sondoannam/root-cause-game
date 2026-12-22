# Execution Plan: Phase 4.5, Visual Craft

Date: 2026-12-21

## Status

Approved by the owner on 2026-12-21 (all nine features, with the defaults
below), after choosing this direction from mockups. Done on 2026-12-21; the
owner saw the gallery and moved on to phase 5 on 2026-12-22.

## Outcome

The game looks hand-made in plain text. Every depth has its own walls,
floor texture, colors and light; the side panel reads like a crafted
instrument panel; there is a title screen, and depth changes, deaths and the
boss have motion of their own. It stays a terminal game: one character per
cell, keyboard first, playable over SSH and in the browser, and just as
readable as today.

## Features

| id | What | Verify |
| --- | --- | --- |
| `p45-gallery` | A tool that renders chosen game screens to PNG (`scripts/gallery`), so every visual PR shows before and after pictures | Running it on `main` writes the picker, one scene per depth, the boss, death and win screens; CI builds it |
| `p45-style` | A written visual style (`docs/product/visual-style.md`) and the tokens behind it: per layer a wall line style, a main color, floor and light colors and a few "code dust" glyphs; readability rules; truecolor, 256 and 16 color fallbacks | The style doc; a test that every layer has a complete style; snapshot per layer in all three color modes |
| `p45-walls` | Walls drawn as joined lines (box drawing), in the layer's line style: rounded, thin, double, heavy, broken; doors and cave edges handled | Join tests for every neighbor mask; snapshots of a room, a corridor, a cave and a vault |
| `p45-floors` | Textured floors from the seed (dots, gaps, rare code dust), and a glyph for every special tile: conveyors `›‹`, legacy `░▒`, privileged `◇`, stairs `▼`, firewall `▓`, tangle `§` | Same seed gives the same texture on all surfaces; every tile kind has a glyph; nothing hides a bug or an item |
| `p45-lighting` | Light as background color: a warm glow round the player, fire and layer light sources, and remembered areas drawn cold and sparse | Light tests (falloff, sources, out-of-view tint); the bug is always the brightest cell on its tile; SSH bytes per move within budget |
| `p45-panel` | A framed side panel: HP bar that shifts color, skill state, an 8-step call-stack track, each bug with HP pips and its intent wrapped to fit, a half-block portrait of the Root Cause; a status bar in segments; a gutter on the log | Snapshots at 80x24 and 40x10; long intents wrap instead of being cut |
| `p45-title` | A title screen: half-block logo over a scrolling incident log, and a menu (new run, keys, options, quit; daily, history and codex join in phase 5); the role picker restyled to match | Snapshot; the menu works by key and mouse on all three surfaces |
| `p45-screens` | Death and win screens framed and drawn to match, and a short card when you reach a new depth naming the layer | Snapshots; a key skips the card at once |
| `p45-motion` | Motion where it tells you something: a sweep between depths, a dissolve when a bug dies, a glitch on the Root Cause, fire and flood that shimmer. All of it respects the motion setting and the frame budget | Effect tests with a fixed clock; reduced motion shows none of it; frame bytes over SSH within decision 0007 |

## Context

- The owner's ask (2026-12-21): the look should be more detailed and crafted,
  and ASCII can be impressive.
- Research, with mockups made on the same scenes as the current game:
  Brogue's per-cell background light, Cogmind's disciplined palette and ASCII
  particles, Caves of Qud's few colors per tile, DCSS's colors per branch,
  out-of-view areas tinted rather than only darkened. Pictures are in the
  project files (`root-cause-previews/visual-research`).
- Decision 0007, the frame budget: under 8 KB per animation frame over SSH,
  20 frames per second there.
- `ui::light` already lights cells in rings and tints by depth; `ui::fx` runs
  the effects and honours reduced motion. Both get extended, not replaced.
- `tachyonfx` (MIT) works with Ratatui 0.30 and has dissolve, sweep and color
  shift effects. Whether to use it or extend `ui::fx` is decided in
  `p45-motion` by trying both on one effect.

## Scope

In scope: how everything looks, on all three surfaces; no rule changes, so
`RULES_VERSION` stays and the bot numbers stay the same.

Out of scope: sound, tiles or pixel graphics, changes to the rules or the
bestiary, phase 5 features (the menu only leaves room for them).

## Design Defaults (owner may change)

- **Line style per layer:** Frontend rounded, API Gateway double, Services
  thin, Message Queue heavy, Database double, Kernel heavy, Legacy broken,
  Root Cause heavy with glitches.
- **Background color** is used only for light, danger and selection. Bugs
  are always the brightest thing on their tile, and danger stays red.
- **Color modes:** truecolor gets the full look; 256 colors the nearest
  colors; 16 colors keeps today's look, so nothing becomes unreadable.
- **A "plain" option** in `o` turns textures, light and portraits off and
  draws walls as `#` again, as today, for slow links, terminals whose fonts
  leave gaps in box characters, and players who prefer it.
- **Fonts:** only characters that common monospace fonts have (box drawing,
  block elements, a few geometric shapes). The browser build ships its font.

## Approach

1. `p45-gallery` first, so every later PR can show pictures.
2. `p45-style`, then `p45-walls`, `p45-floors`, `p45-lighting` (the map).
3. `p45-panel`, `p45-title`, `p45-screens` (the frame round it).
4. `p45-motion` last, measured against the budget.

One PR per feature; each PR body carries gallery pictures, before and after.

## Risks And Recovery

- **SSH cost:** light and texture change more cells per move. Measure with
  the render bench and the SSH byte count; if a move goes over budget, light
  updates fall back to fewer, larger steps, and `plain` stays available.
- **Readability:** a richer map can hide what matters. The rule above (bugs
  brightest, background only for light and danger) is tested, not only
  eyeballed.
- **Fonts and terminals:** some terminals draw box characters with gaps.
  Snapshot tests cover the glyphs; `plain` is the way out.

## Progress

- [x] Owner approval (2026-12-21).
- [x] `p45-gallery`: `crates/gallery` plays to 13 fixed screens from fixed
  seeds and dumps their cells; `scripts/gallery` draws them as PNG, and with
  a base ref side by side. CI runs the dump, so every screen stays reachable.
- [x] `p45-style`: `docs/product/visual-style.md` and `ui::style` (line
  style, wall, floor and light colors and dust per layer). Walls and floors
  take their layer's colors now; the depth tint is off where they do. A
  `look` option (crafted or plain) and `Palette::crafted`, false in 16 colors
  and the accessible schemes.
- [x] `p45-walls`: `ui::walls` joins every known wall face in its layer's
  line style. Two walls link only where they face the same known floor, so
  thick walls give two lines, not a ladder; solid rock is blank; doors and
  firewalls sit in the line. Remembered walls skip the dim, or thin lines
  vanish. SSH bytes per frame unchanged (bench: one move 1519, shake 4027).
- [x] `p45-floors`: `ui::floors` textures bare floor from the seed, depth
  and cell (6 in 7 dots, 1 in 7 gaps, 1 in 40 code dust), and gives special
  tiles their own glyph: stairs `▼`, conveyors `›‹`, privileged `◇`,
  firewall `▓`, tangle `§`. Legacy keeps `:`, not `░▒`, because `░` is the
  fog. Dust sets were changed so no dust glyph means anything else (a test
  checks against every bug, item, tile, field and marker glyph). Effects and
  the throw path draw on textured floor like on dots.
- [x] `p45-lighting`: in the crafted look the player's light glows behind
  the floor in round rings (radius 4) in the layer's light color, the
  stairs in sight glow green, fire as before; channels take the strongest.
  Glow is added to the dark background, never darker than it (this also
  fixes fire glow that drew darker than the terminal at its edge).
  Remembered places are cold (the layer's wall color cooled) and sparse
  (half the floor grain drops out of sight). A test holds bugs, the player,
  items and danger at 3:1 or better over the brightest glow. Bench: one
  move 2630 bytes, shake 5117, under the 8192 budget; widget time 21 µs.
- [x] `p45-panel`: `view/panel.rs`. The side panel is framed in the layer's
  line style with the layer in its top edge; an HP bar that turns yellow at
  half and red, with LOW, at a quarter; the skill and whether it is ready;
  an 8-cell call-stack track; a divider; each bug with HP pips (scaled to
  8) and its plan and notes wrapped to fit; the Root Cause's half-block
  portrait when it is in sight and there is room. The status bar is split
  into segments and the log has a gutter that marks warnings red. Snapshots
  at 80x24 and 40x10; a test checks a long plan wraps whole.
- [x] `p45-title`: `Play::titled` opens on a title screen (`view/title.rs`):
  the name in half blocks over a faint incident log, and a menu (New run,
  Keys, Options, Quit) by arrows and Enter, by the key beside each item, or
  by mouse (hover selects, click picks). Keys and Options close back to the
  title. The browser has no Quit (`without_quit`). All three front ends
  open on it; the SSH test and the web smoke test go through it, the web
  one by a mouse click. The role picker is framed to match. The log behind
  the name is still; it scrolls in `p45-motion`. Also fixed: the gallery's
  base build now has its own target dir, because sharing one let cargo
  reuse the base build for the after pictures.
- [x] `p45-screens`: the death screen is framed in heavy red ("panic"),
  the win screen in double green ("exit 0"), each as tall as what it
  holds. Reaching a depth shows a card in the middle of the map, framed in
  that layer's style, with its name and a line about it, for 36 frames
  (1.2 s locally, 1.8 s over SSH). It is an effect, so any key takes it
  away and still acts (decision 0007), and still motion shows none. A
  shared `panel::frame` now draws every box. The first log line no longer
  names `>` as the stairs, since the crafted look draws them `▼`.
- [x] `p45-motion`: a new depth sweeps in from the left over the card's
  first 10 frames; a dying bug dissolves `▓▒░` where it stood; tiles near
  the Root Cause in sight glitch (about one in eight, eight times a
  second, never over a bug or an item); water shimmers like fire; the
  title's log scrolls a line every 1.5 s. All of it reads the effect clock
  through `Effects::phase` and `Effects::glitch`, which hold still when
  motion is still, and only the crafted look moves. tachyonfx was not
  needed: the effects already had a clock, still mode and the SSH cut,
  so no new dependency. Render bench, SSH: sweep 2408 bytes per frame at
  most, title scroll 2478, under the 8192 budget.

## Decisions

- 2026-12-21: visual craft becomes its own phase before phase 5, at the
  owner's choice.

## Validation

- Snapshot tests per feature and per color mode; `scripts/check.sh`.
- Render bench and SSH bytes per move and per effect, against decision 0007.
- Gallery pictures in every PR, and an owner look at the end.

## Result

Done 2026-12-21: all nine features in `main` (PR #45 to #53). The owner
looked at the before and after gallery and moved on to phase 5 on
2026-12-22. Rules unchanged (`RULES_VERSION` 11), so the bot numbers from
phase 4 stand. SSH frames stay under the 8192 byte budget: one move 2630,
shake 5117, depth sweep 2408, title scroll 2478.
