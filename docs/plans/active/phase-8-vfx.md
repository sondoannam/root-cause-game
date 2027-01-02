# Execution Plan: Phase 8, Effects

Date: 2027-01-01

## Status

Approved by the owner on 2027-01-02 (all seven features, with the defaults
below), after concepts and mockups of all six effect ideas from the phase 7
final check. All seven built on 2027-01-02 (PRs #88 to #91 and
the three after them).

## Outcome

The moments that matter look like they matter. Dying is a kernel panic that
breaks the screen before the stack trace; winning turns the whole floor green
like a build; each role's skill has its own effect; the Root Cause's floor
fills with roots and a heartbeat; fire and torchlight have dust, heat and
embers; the role picker shows a portrait of each role and its skill. All of
it is drawn with the close-up's pixels (half blocks), changes no rule, can be
skipped with any key, has a still form under reduced motion and a lighter
form over SSH.

## Features

| id | What | Verify |
| --- | --- | --- |
| `p8-fx-kit` | Board-wide passes for the close-up, shared by the effects below: tint and desaturate, shift rows sideways, split color channels, let pixels fall, draw sparse particles, a wave front; each takes a fixed clock and the cosmetic random stream, and knows its SSH and still forms | Pass tests with a fixed clock (same input, same cells); still motion gives the still form; the bench reports bytes a frame for each pass at 80x24 and 120x40 |
| `p8-death` | Death as a kernel panic, about 1.2 s: the frame freezes and splits its colors, rows slip sideways while memory garbage (`0xDEADBEEF`, `SIGSEGV`) flickers, the board shatters and falls into a pile, then the panic screen types its stack trace line by line over the shards | Effect tests with a fixed clock; any key skips to the finished panic screen; a held key neither skips twice nor starts a new run; still motion and SSH go straight to the panic screen; the run's replay and score are unchanged; gallery frames of each stage |
| `p8-win` | Winning as a green build, about 2 s: the Root Cause comes apart into pixels that rise and turn green, a green wave sweeps the floor from the bottom up, a pipeline (build, test, lint, deploy) ticks green across the top while checks fall, then the `exit 0` screen | Effect tests with a fixed clock; any key skips; a held key neither skips twice nor starts a new run; still motion shows the green floor for one frame, then `exit 0`; over SSH the pipeline strip and `exit 0` without the wave; gallery frames |
| `p8-skills` | An effect per role skill: Rollback rewinds like tape (the board turns cyan with torn rows, ghosts of the last three steps, HP counting back), Query sends a ring through walls that outlines every bug until the next turn, Hot Reload flies both sprites' pixels across on a curve, Retry shows two orbiting sparks while armed and an orange echo that strikes again with a pixel "x2" | Effect tests per skill with a fixed clock; still forms (Rollback's ring, Query's outlines, the swap with a flash, the sparks still); over SSH no board-wide tint; each under decision 0008's effect limits in the bench |
| `p8-boss` | The Root Cause's floor: roots grow from it a little each turn along the floor (drawn only, they block nothing), a heartbeat every few seconds lights the roots and pulses the screen's edge; once its symptoms are fixed the roots dry to grey and the Root Cause gets a white outline for its six exposed turns | Root growth depends on the seed and the turn only (same run, same roots on every surface); tests that roots never change what is walkable; still motion keeps the roots without the heartbeat; over SSH the heartbeat lights the roots only, every three seconds; snapshots |
| `p8-atmosphere` | Air in the light: dust motes drift and twinkle only where fire or a torch lights the floor, air above fire ripples, embers rise and die; nothing moves in the dark | Effect tests with a fixed clock; off under still motion and over SSH; the bench's idle second with fire stays under decision 0008's 16 KB over SSH (the effect is off there) and within the 4 ms CPU a frame locally |
| `p8-roles` | The role picker with a 24x24 pixel portrait of the chosen role (each with its own idle: the Frontend blinks, the Backend types, the SRE's lamp blinks, the Data role's chart jumps) and a looping preview of its skill under the list | Snapshots with each role chosen; still motion shows the portrait and one preview frame; over SSH the portrait is still and the preview runs at 10 frames a second; the letters and plain looks keep today's picker |

## Context

- The ideas come from the phase 7 final check (PR #85). On 2027-01-01 the
  owner asked for concepts of all six, then chose to plan all six in the
  suggested order.
- Mockups were made on real gallery frames (120x40, close-up) by editing
  pixels: project files `root-cause/vfx-ideas/` (`1-skills.png` to
  `6-roles.png`, a README with timings and SSH notes, and the scripts).
- Decision 0008 keeps an effect frame over SSH under 8 KB and a second of
  effect under 64 KB, and says effects that repaint the whole board give way
  over SSH. A full close-up board is about 60 KB a frame at 120x40, so death,
  win, Rollback's tint and the boss's edge pulse are local and browser only;
  over SSH each has the lighter form in the table.

## Scope

In scope: how these moments look and move, on all three surfaces, in the
crafted (pixel) look. No rule changes: `RULES_VERSION` stays, replays and
scores are unchanged, the bot numbers stay the same. Cosmetic randomness
comes from the cosmetic stream only.

Out of scope: sound, new views, rule changes for the roots, effects in the
letters and plain looks (they keep today's effects), new bugs or items.

## Design Defaults (owner may change)

- **Memory garbage on the board during the panic:** an exception to
  visual-style rule 20 (no letters over the pixel board for an effect), for
  the panic's glitch stage only, a few frames long.
- **Roots are drawn only:** they show pressure on the boss floor and block
  nothing. Giving them an effect would be a rule change and a new balance
  pass.
- **Any key skips** death and win straight to their final screen, and a key
  held from the last turn cannot also start a new run. No front end reports
  key repeats today (SSH input is bytes, the terminal and web front ends do
  not read repeat flags), so a fresh key is defined per surface: in the
  terminal and over SSH, the final screen ignores keys until input has been
  quiet for longer than a usual key-repeat delay (half a second); on the web,
  keydown events with `repeat` set are ignored.
- **Lengths:** death about 1.2 s, win about 2 s, skills 0.4 to 0.6 s,
  heartbeat every 4 s locally.
- **Portraits:** drawn by hand as masks in code beside the sprites
  (`ui::sprites`), a few colors each; the mockup's portraits are sketches.

## Approach

1. `p8-fx-kit`, with the bench measuring each pass.
2. `p8-death`, `p8-win` (every run ends in one of them).
3. `p8-skills`.
4. `p8-boss`.
5. `p8-atmosphere`.
6. `p8-roles`.

One PR per feature, each with gallery frames before and after.

## Risks And Recovery

- **SSH bytes:** board-wide passes are far over 8 KB a frame. Each has an SSH
  form in the table, and the bench fails any effect frame over decision
  0008's limits.
- **CPU per frame:** falling pixels and dust are per pixel. Passes run only
  while an effect plays; dust is limited to lit pixels near a light and to a
  fixed count; the bench checks the 4 ms a frame.
- **Too much:** effects that play often (skills) stay short and local to the
  tiles involved; the long ones play once a run. Still motion turns all of
  it off or still.
- **Readability during an effect:** the player and bugs stay drawn above
  tints, rings and roots, except in the death's shatter stage where the run
  is already over.

## Progress

- [x] Owner approval (2027-01-02). Review note folded in: how a fresh key
  is told apart from a held one on each surface.
- [x] `p8-fx-kit` (`ui::passes`: tint, glitch, color split, fall, sparks,
  wave, edge glow, scanlines; `Pass::allowed` keeps all off under still
  motion and the board-wide ones off over SSH. A frame of each in 256
  colors: 4 to 8 KB, the fall 14 to 17 KB, sparks under 1 KB)
- [x] `p8-death` (`ui::ending`; the panic is 36 frames: freeze 5, glitch 8,
  fall 14, typing 9. `Play::set_clock_ms` from each front end arms the
  held-key guard; without it, as in tests, every key counts)
- [x] `p8-win` (60 frames: rise 12, sweep 24, pipeline 24; the Root
  Cause's fall in the same events places the rise. The still form holds the
  green floor 15 frames, half a second)
- [x] `p8-skills` (`ui::skillfx`; Rollback 15 frames, Query 16, Hot
  Reload 10, Retry's echo 8. Over SSH Query draws one ring and no grid;
  Rollback, Hot Reload and Retry stay under 1.2 KB a frame)
- [x] `p8-boss` (`ui::roots`; seven roots of up to 22 tiles, 3 pixels a
  turn; a beat every 2.4 s locally and 3 s over SSH; `Game::turns_on_depth`
  is a new read-only getter, no rule change)
- [x] `p8-atmosphere` (`ui::air`; over fire only: dust in the torch's light
  was dropped, since it would keep a screen at rest redrawing at 30 frames
  a second; a fire frame close up takes 0.3 ms in the bench)
- [x] `p8-roles` (`ui::portraits`; the faces are the mockup's 12x12 drawn at
  two pixels a dot; previews loop every 2.4 s)
