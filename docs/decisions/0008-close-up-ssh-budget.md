# 0008 Byte Budget For The Close-Up Over SSH

Date: 2026-12-23

## Status

Accepted (agent, 2026-12-23, from the `p7-budget` measurements, under the
owner's approval of phase 7; the owner may supersede it). Supersedes the
parts of [0007](0007-frame-budget.md) named below; the rest of 0007 stands.

## Context

Phase 7 draws the map in pixels: a close-up of 4x4 pixels a tile, lit per
pixel, with sprites and moving fields. Decision 0007 budgeted effect frames
(8 KB) and seconds of effect (64 KB) for a map of one character a tile, where
a move cost about a hundred bytes. A lit close-up changes far more cells a
move: every pixel the torch reaches shifts when the player steps, and fire,
water and fog move with no key pressed.

Measured on 2026-12-23 with `cargo bench -p root-cause --bench render`
(release, 256 colors, the depth palette, 20 frames per second):

| Measure | 80x24 | 120x40 |
| --- | --- | --- |
| One move, close up | 10,228 B | 11,872 B |
| Hit flash, worst frame | 181 B | 181 B |
| Hurt pulse, worst frame | 2,367 B | 2,181 B |
| Into a new depth (card, no melt over SSH), worst frame | 606 B | 971 B |
| A second at rest with fire, water and fog in sight | 3,041 B | 3,041 B |

## Decision

1. **A move over SSH stays under 16 KB** at 80x24 and 120x40 (0007 set no
   per-move limit). The bench fails above it.
2. **Idle motion over SSH stays under 16 KB a second**: fields, flicker and
   bobbing step once a second over SSH instead of four times. The bench
   fails above it.
3. Effect frames keep 0007's 8 KB and 64 KB a second. Effects that would
   repaint the whole board give way over SSH: the melt into a new depth is
   replaced by the card alone.
4. **Slow links get the whole floor**: when an SSH client has had frames
   waiting for over two seconds without the writer catching up, the session
   switches once to the overview (2x2 pixels a tile, fewer changed cells a
   move) and says so in the log; `z` brings the close-up back.
5. Colors over SSH are graded to the depth's small palette with a fixed
   dither (feature `p7-pixels`), and the dead-zone camera keeps most moves to
   the tiles that change (feature `p7-closeup-map`).

## Alternatives Considered

1. Light per tile over SSH (each tile one color): about a third of the bytes
   a move, but the torch then steps in blocks, which loses most of what the
   close-up is for. Kept in reserve if a move goes over budget.
2. The overview as the SSH default: cheapest, but most players on a normal
   connection would never see the close-up.
3. No idle motion over SSH: saves 3 KB a second; the fields then read as
   painted on.

## Consequences

Positive:

- A move costs about 12 KB at worst: at 1 Mbit/s that is a tenth of a
  second, and a slow link falls back on its own.

Tradeoffs:

- Fields move in one-second steps over SSH.
- The slow-link switch is a heuristic on the writer's queue; a link that
  stalls briefly can trip it once. The player can switch back.

## Follow-Up

- Re-measure when the renderer, the palette or the light changes, and
  supersede this record when a limit moves.
