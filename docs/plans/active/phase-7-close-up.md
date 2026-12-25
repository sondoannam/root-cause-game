# Execution Plan: Phase 7, Close-up

Date: 2026-12-23

## Status

Approved by the owner on 2026-12-23 (all nine features, with the defaults
below), after choosing the close-up from three mockups.

## Outcome

The map stops being letters on a grid and becomes a lit, living place, still
drawn only with characters. Each tile is 4x4 pixels made of half blocks
(`▀` with a foreground and a background color), so every bug is a small
sprite with its own shape, color, outline and idle motion; walls stand up
with a lit top and a face covered in code; light comes from the player, the
bugs, the stairs and fire, and walls cast real shadows. `z` switches to the
whole floor at 2x2 pixels a tile. It stays a terminal game: no image
protocol, every pixel is a character cell, it runs over SSH and in the
browser, and the plain look with letters stays one option away.

## Features

| id | What | Verify |
| --- | --- | --- |
| `p7-pixels` | A pixel canvas in `ui`: two pixels per cell with `▀`, a tone curve, bloom, a palette per depth with ordered dithering (fewer distinct colors, fewer bytes), and the gallery drawing half blocks exactly | Canvas tests (blit, bloom, palette mapping); the same scene gives the same cells; gallery pictures of every depth |
| `p7-closeup-map` | The close-up board: 4x2 cells per tile, a camera with a dead zone (it scrolls only when the player nears an edge), walls with a lit cap and a code-striped face, floor texture from the seed, every special tile (stairs, conveyors, legacy, privileged, firewall, tangle, doors), remembered areas cold and flat, and faint code drifting in the unknown | Every tile kind is drawn; texture is the same for the same seed on all surfaces; camera tests (no scroll inside the dead zone); snapshots at 80x24 and 120x40 |
| `p7-light` | Light per pixel with wall shadows: the player's torch, each bug in sight in its own color, the stairs, fire; worked out once per turn per tile and only flickered per frame | Light tests (falloff, shadow behind a wall, colors add); a bug is always brighter than the floor under it; the CPU cost per frame stays inside decision 0007 |
| `p7-sprites` | A 4x4 sprite for each of the 27 codex bugs and the Leaked Block, the player per role and every item kind, with a dark outline, a shadow and a small idle motion; the Root Cause as a 2x2-tile sprite; attack telegraphs as a pulsing red outline on the target tile | A test that no two bug kinds share shape and color; `;` look still names everything; snapshots of a crowded fight |
| `p7-fields` | Fire, flood and fog drawn per pixel and moving: flames that rise, water that ripples, fog that drifts | Effect tests with a fixed clock; reduced motion shows them still; snapshots |
| `p7-overview` | A rebindable key (default `z`, listed on the keys screen) toggles the whole floor at 2x2 pixels a tile (the "top-down 2.0" mockup); where the floor is wider than the screen it scrolls with the same dead-zone camera; a braille minimap sits in the side panel in close-up; travel, mouse and look work in both. A saved keys file that already uses `z` keeps it: the new default steps aside instead of making the file invalid | Key and mouse tests in both views; a saved `explore = z` still loads; terminals below 80x24 start in the overview; snapshots at 80x24 and 40x10 |
| `p7-panel` | The side panel's focus portrait: the nearest bug the player can see (the same rule as the panel list and `;` look, never one behind a wall), or the one under `;`, drawn large and lit, with its HP and what it is about to do; the HUD restyled to match | Snapshots; the portrait follows the look cursor |
| `p7-transitions` | Going down as a diff: the old floor melts away column by column with a hunk header and `+`/`-` gutter; a bug dissolves into pixels when it dies; a raymarched title (roots round a red core) as a still or slow loop | Effect tests with a fixed clock; any key skips; reduced motion shows a cut |
| `p7-budget` | SSH stays fast: palette-indexed colors, the dead-zone camera, flicker and idle motion off or slowed over SSH, the overview when a link is slow; decision 0008 records the byte budget per move and per frame for this look, superseding the parts of 0007 it changes | Bytes per move, per frame and per second of effect measured by the render bench at 80x24 and 120x40; over the limits in decision 0008 (or 0007's 64 KB per second where 0008 keeps it) the bench fails |

## Context

- The owner's asks (2026-12-23): a research phase for a "breaking changes"
  look that is truly impressive; then: keep top-down for now but make it a
  real breakthrough; single letters (H, F, ...) are hard to read; then, from
  three choices, the close-up as the main view with `z` for the whole floor.
- Mockups were made on real floors in `research/visual-lab` (branch
  `research/visual-lab`, outside the workspace and CI). Pictures:
  project files `root-cause/research-visual/` (first person, title, top-down
  2.0, close-up).
- Measured there (crossterm backend, 120x40): today's map about 5 KB per full
  frame; close-up 60 to 75 KB per full frame and 17 to 57 KB per animated
  frame. Rounding colors to 32 levels cut the first-person view from 64 KB
  to 24 KB, but bands badly, which is why `p7-pixels` uses a palette per depth
  with dithering instead.
- Decision 0007 limits an SSH animation frame to 8 KB and an effect to 64 KB
  per second. The close-up can only meet that with the measures in
  `p7-budget`; the decision is superseded only where measurements say so.
- Half blocks with truecolor render in nearly every terminal. Octants (2x4
  pixels a cell) would allow 8x8 sprites but only kitty, Ghostty and
  VTE-based terminals draw them themselves; images (Kitty, Sixel) do not work
  in the browser build and are fragile over SSH and tmux. Neither is used.

## Scope

In scope: how the map and its frame look and move, on all three surfaces.
No rule changes: `RULES_VERSION` stays and the bot numbers stay the same.

Out of scope: a first-person or 3D view (the owner wants several views
later; the first-person mockup is kept for that), octant "HD" sprites, sound,
image protocols, changes to rules or the bestiary.

## Design Defaults (owner may change)

- **Close-up is the default** wherever the terminal is at least 80x24;
  below that, and in the browser on a narrow window, the overview.
- **Plain look stays:** `o` → look → plain draws the map with letters as
  today, for screen readers, slow links and players who prefer it. 16-color
  terminals get the overview with the phase 4.5 look.
- **Readability rules, tested:** bugs are always the brightest thing on
  their tile and keep a dark outline; danger is red and nothing else is that
  red; the player is warm yellow and no bug uses it.
- **Over SSH:** palette-indexed colors, no flicker, idle motion at 4 frames
  per second, transitions shortened; the full look locally and in the
  browser.
- **Sprites:** drawn by hand as 4x4 masks in code (`ui::sprites`), one
  palette color each, so they stay legible in 256 colors.

## Approach

1. `p7-pixels`, then `p7-budget`'s measurement harness, so every later PR
   reports bytes per move and per frame.
2. `p7-closeup-map`, `p7-light`, `p7-sprites` (the board).
3. `p7-overview`, `p7-panel` (the frame round it).
4. `p7-fields`, `p7-transitions` (motion), then the rest of `p7-budget`.

One PR per feature, each with gallery pictures before and after.

## Risks And Recovery

- **SSH bytes:** the biggest risk. The dead-zone camera keeps most moves to a
  few changed tiles; if a move still goes over budget, light updates fall
  back to whole tiles and the overview becomes the SSH default.
- **CPU per frame:** per-pixel shadows are costly. Light is worked out once
  per turn per tile and cached; frames only apply flicker. The bench checks
  the 4 ms per frame from decision 0007.
- **Readability in a crowd:** 4x4 sprites can blur together. The outline,
  the brightness rule and the focus portrait carry identity; `;` look and the
  plain look remain.
- **Terminal quirks:** some fonts leave gaps between half blocks. The
  gallery draws them exactly; the plain look is the way out.

## Progress

- [x] Owner approval (2026-12-23). Review notes folded in: the overview key is
  a rebindable binding, small terminals scroll the overview, the portrait
  shows only visible bugs, the sprite set is named, and the budget checks
  bytes per second too.
- [x] `p7-pixels` (sample scene, 120x40, depth 3: full color 91 KB a full
  frame and 74 KB when the light moves; the depth's dithered palette 36 KB
  and 9.5 KB; as 256-color indices 20 KB and 4 KB)
- [x] `p7-closeup-map` (things on the board are their letter in the tile's
  middle until `p7-sprites`; light is per tile until `p7-light`. SSH one
  move: 6 KB at 80x24, 7 KB at 120x40, from the light rings moving with
  the player)
- [x] `p7-light` (lamps reach what they see by the same shadowcasting
  as sight; light depends on the turn only, fire flickers. SSH one move
  rose to 10 KB at 80x24 and 12 KB at 120x40: smooth falloff changes every
  lit pixel; `p7-budget` decides whether light goes per tile over SSH)
- [x] `p7-sprites` (`ui::sprites`; every bug a shape of its own, the
  player per role in the scheme's color, every item; lamps glow in each
  bug's color. The browser smoke test checks the board at 27 rows and the
  player at 22, where the map is a character a tile)
- [x] `p7-fields` (worked on the floor's pixels so they flow across
  tiles: flames scroll up from each tile's foot, two ripples cross on water,
  fog banks slide east; four steps a second, still under reduced motion)
- [x] `p7-overview` (`z`, rebindable; below 80x24 the whole floor;
  braille minimap in the panel close up. Added a third look, `letters`, so
  the phase 4.5 map stays one option away: `o` → look cycles crafted
  (pixels), letters, plain)
- [x] `p7-panel` (the bug in focus large under the list: the one under
  the look cursor, else the Root Cause, else the nearest; the minimap
  above it where there is room; the letters look keeps the boss portrait)
- [x] `p7-transitions` (close up, a new depth melts the old floor away
  as a diff for 18 frames: red deleted lines drip down column by column, a
  green wash over what comes in, a `-`/`+` margin and a hunk header, the
  card from halfway; over SSH the card alone. A dying bug's sprite comes
  apart into pixels. The title's emblem, roots round a red core, is
  raymarched and turns slowly, still over SSH. Also fixes the depth card,
  which the close-up drew scattered over its scratch map)
- [x] `p7-budget` (decision 0008: a move under 16 KB over SSH, idle
  motion under 16 KB a second by stepping once a second over SSH, the card
  alone into a new depth, slow links switch once to the whole floor; the
  bench measures and gates each; measurement first landed in #76)
