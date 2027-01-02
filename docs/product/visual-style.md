# Visual Style

Root Cause is a terminal game that should look hand-made: one character per
cell, keyboard first, as readable over SSH as on a local terminal. This page
is the style; `crates/ui/src/style.rs` holds the values the game draws with,
and `scripts/gallery` shows the result.

## Rules

1. **Bugs come first.** A bug is the brightest thing on its tile, and its
   color never appears on walls or floors. Wall colors stay at or below a
   bug's luminance; a bug stands out from the floor by at least 2.5:1.
2. **Background color means something.** It is used for light, danger and
   selection only, never for decoration.
3. **Danger stays red** on every layer and in every scheme.
4. **Each layer is a place.** It has one line style for walls, one main
   color, one floor color, one light color and a few faint "code dust"
   glyphs from its kind of code.
5. **Nothing is lost in fewer colors.** Truecolor gets the full look, 256
   colors the nearest xterm colors, and 16 colors the plain look. The
   accessible schemes (deuteranopia, high contrast) keep their own colors on
   every layer.
6. **Plain is always there.** `o` → look → plain draws `#` walls and `.`
   floors in the palette's colors: for slow links, fonts that draw box
   characters with gaps, and taste. `o` → look → letters keeps each layer's
   crafted style a character a tile (the phase 4.5 map); the default,
   crafted, draws in pixels.
7. **Walls are lines the player has seen.** A wall links to the walls
   beside it only where both face the same known floor, so a thick wall
   between two rooms is two lines and the rock behind a face stays blank.
   Joining uses only what the player knows: it never shows a wall early.
8. **Floors have grain, not noise.** Bare floor is mostly dots with a few
   gaps and, rarely, a speck of the layer's code dust, all from the seed so
   a run always looks the same. Dust never uses a glyph that means
   something. Special tiles have their own glyph: stairs `▼`, conveyors
   `› ‹`, privileged `◇`, firewall `▓`, tangle `§`, legacy `:`.
9. **Light is background, added to the dark.** The player's light glows
   behind the floor in round rings, in the layer's light color; the stairs
   and fire glow too. Glow never makes a cell darker than the background,
   and a bug, the player, an item or danger stays at least 3:1 over the
   brightest glow. Out of sight is cold and sparse: the layer's wall color
   cooled, and half the floor grain gone.
10. **Glyphs from common fonts only:** ASCII, box drawing, block elements and
   a few geometric shapes. Nothing wider than one cell.

11. **Pixels are half blocks.** The close-up (phase 7) draws two pixels a
   cell with `▀`: the top pixel in front, the bottom one behind
   (`crates/ui/src/pixels.rs`). Pixels hold light; a color at full
   brightness shows as itself and anything brighter fades toward white.
   Locally and in the browser every pixel keeps its own color; over SSH and
   in 256 colors each depth draws from its own small palette (its surfaces
   under its light, its light, the shared colors at full strength) with a
   4x4 ordered dither, kept far enough apart that a flat area never
   speckles. `scripts/gallery` shows each depth's sample scene, full color
   on the left and the palette on the right.
12. **Close up, a tile is 4x4 pixels** (4x2 cells), on screens of 80x24 and
   up in the crafted look with more than 16 colors
   (`crates/ui/src/closeup.rs`). Walls have a lit cap and, with a floor in
   front, a face of code; floors a grain from the seed; every special tile
   a small picture of its own. In sight is lit pixel by pixel by lamps that
   add: the player's torch, each bug in sight, the stairs and fire, each
   reaching only what it can see, so walls cast shadows
   (`crates/ui/src/lamps.rs`). Remembered is flat and
   cold, unknown is dark with faint code drifting down. The camera moves
   only when the player nears an edge (a dead zone of a quarter of the
   view). Smaller screens and 16 colors keep a character a tile.
13. **Close up, things are sprites** (`crates/ui/src/sprites.rs`): 4x4 masks
   in one color each, with a dark outline and a shadow; every bug its own
   shape, never the player's yellow or the danger red; the player per role
   in the scheme's color; items low in their tile in the item color; the
   Root Cause 8x8. A bug from deeper down, or the player about to be hit, is
   outlined in red; a tile about to be hit has a pulsing red frame. Some
   bugs bob a pixel when awake.
14. **The whole floor is 2x2 pixels a tile**: `z` switches between it and
   the close-up, and screens below 80x24 always show it. Sprites shrink to
   their 2x2 shapes; the same dead-zone camera scrolls it. Close up, the
   panel shows the floor in braille under the bug list when there is room,
   the player's cell in their color and the stairs' in theirs.
15. **The panel shows one bug up close**: the one under the look cursor,
   or else the Root Cause, or else the nearest, as its sprite three pixels
   a pixel (the Root Cause two) on a glow of its color, lit from the top
   left, with its name, health and plan under it. Only bugs the list shows
   are drawn there.
16. **Fields move across tiles, not inside them**: flames scroll up and go
   white-hot at their tips with dark scorch between tongues, two ripples
   cross on water with light on their crests, fog drifts east in banks. All
   of it is hash noise and triangle waves (no sines), so every machine
   draws the same frame, at four steps a second; reduced motion holds it
   still.
17. **A new depth is a diff**: close up, the old floor melts away for 18
   frames as deleted lines in red, dripping down column by column, with a
   green wash over the new floor as it comes in, a `-`/`+` margin and a
   hunk header (`@@ -2,1 +3,1 @@ API Gateway → Services`); the card comes
   up halfway. Over SSH the card alone shows the change. Any key skips.
18. **Bugs come apart**: close up, a dying bug's sprite flashes white and
   its pixels fly out and up, fewer each frame, for 6 frames.
19. **The title has an emblem** in pixels: roots wound round a red core,
   raymarched (sums, products and square roots only, so it is the same
   everywhere), turning a step four times a second, still over SSH. It
   sits over the name where there is room, else beside it, and the
   incident log shows through around it.
20. **Short effects are pixels too** close up: whoever is hit flashes white
   with a red edge, a thrown item flies as its sprite with a two-tile wake,
   a jump leaves a dotted line and a broken package throws shards. No
   letter is drawn over the pixel board for an effect, except the memory
   garbage of a panic (rule 22) and the pipeline and checks of a win
   (rule 23).
21. **A sprite never reads as a letter**: a bug's 4x4 shape is a creature,
   not its glyph (the letters look keeps the glyphs).
22. **A death is a kernel panic** close up, about 1.2 s: the board freezes,
   turns red and splits its colors; rows slip sideways while memory garbage
   (`0xDEADBEEF`, `SIGSEGV`) flickers over it for a few frames; the board
   falls apart into a pile at the bottom; then the panic screen types its
   stack trace behind a cursor. Any key skips to the finished screen, and a
   key held from the last turn starts nothing until keys have been quiet
   for half a second. Over SSH and under still motion, the panic screen
   comes at once.
23. **A win is a green build** close up, 2 s: the Root Cause rises apart,
   each pixel turning from violet to green; a green wave sweeps the floor
   from the bottom; a pipeline (build, test, lint, deploy) ticks green
   across the top while checks fall; then `exit 0`. Over SSH the pipeline
   alone ticks over the board; under still motion the floor shows green,
   unmoving, for half a second. Keys at the end work as after a panic.
24. **Each skill has its own look** close up, under a second: Rollback
   turns the board to cyan tape (torn rows, scanlines) while ghosts slide
   the player back and the HP counts back; Query's teal ring runs out
   through walls and outlines each bug out of sight as it passes, for as
   long as telemetry lasts; Hot Reload flies both sprites' pixels across
   on curves and flashes both tiles; Retry circles the player with two
   orange sparks while armed, and its second blow echoes in orange with a
   pixel "x2". Over SSH no skill tints the whole board; still motion keeps
   Rollback's ring, the swap's flash, the "x2" and the outlines.
25. **The Root Cause's floor is alive** close up: violet roots grow from it
   along the floor, a few pixels a turn (drawn only: they block nothing),
   and a heartbeat every 2.4 s runs out along them in two thumps while the
   board's edge pulses. Once its symptoms are fixed the roots dry to grey
   and the Root Cause is outlined in white while exposed. Over SSH the beat
   lights the roots only, in one flash every 3 s; still motion keeps the
   roots, unlit.
26. **Fire moves the air** close up: dust motes drift and twinkle in its
   light, the air above it ripples a pixel either way, and embers rise and
   die. Only over fire, so a screen at rest stays still and costs nothing;
   off over SSH and under still motion.
27. **The role picker shows who you are**, in the crafted look: the chosen
   role's 24x24 portrait on the right, each with an idle of its own (the
   Frontend blinks, the Backend types, the SRE's lamp blinks, the Data
   role's chart jumps), and a looping preview of its skill under the list.
   Over SSH the portrait is still and the preview steps ten times a second;
   still motion shows one frame of each; letters and plain keep the list.

## Layers

| Depth | Layer | Walls | Main color | Light | Code dust |
| --- | --- | --- | --- | --- | --- |
| 1 | Frontend | rounded `╭─╮` | teal | warm white | `{ } ; <` |
| 2 | API Gateway | double `╔═╗` | amber | warm | `" ' ;` and a backtick |
| 3 | Services | thin `┌─┐` | green | pale green | `) ] } <` |
| 4 | Message Queue | heavy `┏━┓` | violet | cold blue | `¦ '` and a backtick |
| 5 | Database | double `╔═╗` | gold | warm | `_ ' ; ¦` |
| 6 | Kernel | heavy `┏━┓` | red | rose | `_ ¬ '` |
| 7 | Legacy | broken heavy | sepia | orange | `; ' "` and a backtick |
| 8 | Root Cause | heavy, glitching | magenta | pink | `¿ ¡` |

## Where it comes from

- Brogue: light as background color, so a lit room glows.
- Cogmind: a disciplined palette, one main color per area, and terrain kept
  quiet so units and effects read.
- Caves of Qud: few colors per tile, chosen, not mixed.
- DCSS: a wall and floor color per branch.
- Several roguelikes: out of view is tinted and thinned, not only darkened.

The mockups that led here are in the project files
(`root-cause-previews/visual-research`).
