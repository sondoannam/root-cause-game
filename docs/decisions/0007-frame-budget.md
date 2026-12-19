# 0007 Animation Frame Budget

Date: 2026-12-19

## Status

Accepted (agent, 2026-12-19, from the `p0-render-budget` measurements, under
the owner's go-ahead to continue phase 0 alone; the owner may supersede it)

## Context

Phase 3 adds animation (hit flash, screen shake, projectiles, particles). We
need to know what a frame costs before designing effects, on all three
surfaces, and the SSH front end pays for every byte.

Measured on 2026-12-19 with `cargo bench -p root-cause-tui --bench render`
(release, Intel Xeon 2.3 GHz, 80x40, crossterm backend into memory), and a
replay of worst-case frames into tmux 3.4:

| Frame | Median | p99 | Bytes |
| --- | --- | --- | --- |
| Game screen widget into a buffer | 9 us | 24 us | n/a |
| One move (widget, diff, ANSI) | 34 us | 53 us | 119 |
| Screen shake, whole screen one column | 58 us | 87 us | 2,867 |
| Worst case: every cell new glyph, fg and bg, truecolor | 0.96 ms | 1.04 ms | 110,284 |
| Terminal side: tmux parsing that worst case | 3.9 ms | n/a | 110,284 |

## Decision

1. Animations run at most 30 frames per second locally and in the browser
   (one frame every 33 ms), and at most 20 over SSH.
2. One frame may spend at most 4 ms of our CPU (draw, diff, encode). The worst
   case measured is a quarter of that.
3. Over SSH an animation frame should stay under 8 KB and an effect under
   64 KB per second on average. A full-screen truecolor change (110 KB) is
   not an animation frame; effects like that degrade over SSH (for example a
   border flash in place of a full-screen tint).
4. Input never waits for an animation: a key press applies at once and skips
   any animation in flight (design pillar "respect the player's time").
5. Re-measure with the same benchmark when the renderer, Ratatui or the effect
   set changes, and update this record by superseding it.

## Alternatives Considered

1. 60 fps everywhere: fine for the CPU, but a full-change frame at 60 fps is
   6.6 MB/s over SSH and the terminal would spend about a quarter of every
   frame parsing.
2. No animation over SSH: loses game feel for the "play with nothing
   installed" audience; the measured cost of typical effects is small.

## Consequences

Positive:

- Effects can be designed against numbers; typical turns cost tens of
  microseconds and about a hundred bytes.

Tradeoffs:

- The terminal emulator's cost was measured only in tmux; GPU terminals are
  usually faster, Windows' legacy console slower. Phase 3 should re-check on
  Windows Terminal.

## Follow-Up

- Phase 3 animation layer: enforce the fps caps and the SSH byte budget in
  code, and add the bench to CI as a regression signal.
