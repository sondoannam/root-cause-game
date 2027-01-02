# Progress

One entry per session, newest first, five lines at most: what changed, what was
verified and how, what is next.

## 2027-01-02: phase 8, roles

- `p8-roles`: the picker shows the chosen role's 24x24 portrait with its
  idle and a looping skill preview (`ui::portraits`); phase 8 is built.
  Verified: portrait and preview tests, a picker test per look and motion,
  the bench's picker second over SSH (3.4 KB at 120x40), gallery 01a-01d.
  Next: the owner plays phase 8; release steps wait on the owner.

## 2027-01-02: phase 8, atmosphere

- `p8-atmosphere`: over fire, dust, rippling air and embers (`ui::air`),
  locally only; no dust in the torch's light, which would keep a screen at
  rest redrawing 30 times a second. Verified: fixed-clock air tests, local
  and SSH view test, bench (a fire frame 0.3 ms), gallery 3g. Next:
  `p8-roles`.

## 2027-01-02: phase 8, boss

- `p8-boss`: roots grow from the Root Cause each turn (`ui::roots`, drawn
  only, from the seed, its tile and `Game::turns_on_depth`); a heartbeat
  lights them and pulses the edge; exposed, they dry and it is outlined.
  Verified: root and view tests near it, bench idle second in sight of it,
  gallery 18a and 18b. Next: `p8-atmosphere`.

## 2027-01-02: phase 8, skills

- `p8-skills`: Rollback rewinds like tape, Query's ring outlines bugs
  through walls, Hot Reload flies both sprites across, Retry's sparks and
  orange "x2" echo (`ui::skillfx`). Verified: a fixed-clock record test per
  skill with still forms, no board tint over SSH, the bench's SSH limits
  (Query thinned to one ring there), gallery 39 and 3a to 3f.

## 2027-01-02: phase 8, win

- `p8-win`: a win close up is a green build (the Root Cause rises apart,
  a green wave, a pipeline ticking while checks fall, then `exit 0`); over
  SSH the pipeline alone, still motion a green floor for half a second.
  Verified: stage, record and view tests, gallery 36 to 38.

## 2027-01-02: phase 8, death

- `p8-death`: a death close up is a kernel panic (freeze and red split,
  glitch with memory garbage, the board falls into a pile, the screen types
  in); over SSH and still, the screen at once. Keys at the end wait for
  half a second of quiet; the web drops repeats. Verified: stage, guard and
  view tests, gallery 32 to 35.

## 2027-01-02: phase 8, effects kit

- Plan approved (#86). `p8-fx-kit`: `ui::passes`, eight board-wide passes
  the death, win and skill effects share; none reads a clock, each says
  where it may run. Fixed a race in the web smoke test (#87). Verified:
  pass tests, bench prints each pass's bytes at 80x24 and 120x40.

## 2026-12-24: phase 7, final check

- Audit of every depth close up and on the whole floor. Fixed: hit flashes
  and throws were invisible close up (drawn as cell styles the pixel board
  ignored), now pixels; Thundering Herd and Priority Inversion read as `h`
  and `T`, redrawn; remembered tiles on the whole floor were too dark.
  Verified: new pixel-effects test, gallery, all checks.

## 2026-12-23: phase 7, budget

- `p7-budget` done: decision 0008 (move under 16 KB over SSH: 10-12 KB
  measured; idle fields 3 KB a second; slow links switch once to the whole
  floor). Bench gates both; `root-cause-ui` gains a `testing` feature for
  `Play::game_mut`. Verified: bench `--check`, slow-link SSH test.

## 2026-12-23: phase 7, transitions

- `p7-transitions`: the diff melt into a new depth (card from halfway, card
  alone over SSH), bugs coming apart in pixels, the raymarched title
  emblem. Fixed: close up, the depth card was drawn into the scratch map
  and came out as scattered letters. Verified: melt, SSH, dissolve and
  emblem tests; bench within budget.

## 2026-12-23: phase 7, fields

- `p7-fields`: fire, water and fog drawn per pixel and moving across tiles.
  Verified: a fixed-clock test (moves between steps, same clock same frame,
  still under reduced motion), snapshot.

## 2026-12-23: phase 7, panel

- `p7-panel`: close up, the panel draws the bug in focus large (look
  cursor, else the Root Cause, else the nearest) with its name, health and
  plan; the minimap sits above it where there is room. Verified: focus test,
  snapshots, gallery.

## 2026-12-23: phase 7, overview

- `p7-overview`: `z` (rebindable, steps aside for an old keys file that
  uses it) toggles the whole floor at 2x2 pixels; below 80x24 it is the
  default; braille minimap in the panel; new `letters` look keeps the
  phase 4.5 map. Verified: key, mouse, look and small-screen tests.

## 2026-12-23: phase 7, sprites

- `p7-sprites`: `ui::sprites` masks for 28 bugs, 4 roles, 20 items, the Root
  Cause 8x8; outline, shadow, bob, red frames on tiles about to be hit.
  Verified: shape and color tests, crowded-fight snapshot, look names them.
  The browser smoke test now checks the board, then the `@` at 22 rows.

## 2026-12-23: phase 7, light

- `p7-light`: `ui::lamps` lights the close-up per pixel: torch, bugs in
  sight, stairs, fire; each reaches what it sees (shadowcasting), lamps add.
  Verified: falloff, shadow, adding, bug light tests; bench 0.6 ms a move.
  SSH move 10 to 12 KB (smooth falloff). Next: `p7-sprites`.

## 2026-12-23: phase 7, close-up map

- `p7-closeup-map`: `ui::closeup` paints the board 4x4 pixels a tile with a
  dead-zone camera; things stand on it as letters until `p7-sprites`; the
  mouse reads the drawn layout. Verified: tile, seed, light, camera and
  click tests; snapshots at 80x24 and 120x40; bench under 4 ms a frame.
  SSH move 6 to 7 KB (light rings). Next: `p7-light`.

## 2026-12-23: phase 7, budget measurement

- `p7-budget` (first part): the render bench measures the SSH budget at
  80x24 and 120x40: bytes per move, the largest effect frame and bytes per
  second of each effect, and fails over decision 0007's 64 KB a second too.
  Verified: `render --check`. `passes` stays false until decision 0008.

## 2026-12-23: phase 7, pixels

- `p7-pixels`: `ui::pixels` canvas (two pixels a cell with `▀`, tone curve,
  bloom), a palette per depth with a 4x4 ordered dither, gallery sample
  scenes for depths 1 to 8, and a pixel case in the render bench. Verified:
  10 canvas tests; bench at 120x40: palette 36 KB a full frame vs 91 KB,
  9.5 KB vs 74 KB when the light moves. Next: `p7-budget` measurement.

## 2026-12-22: phase 6, trailer

- `p6-trailer`: `root-cause-sim --cast FILE.rcr [--size WxH] [--speed MS]`
  writes a replay, as the game draws it at 30 frames a second, as asciicast
  v2; `docs/media/trailer.cast` (SRE golden run, 17 s) via
  `scripts/record-trailer.sh`. Verified: header, ordered events, the killer
  on screen, byte-identical twice; CI records it. Phase 6 built.

## 2026-12-22: phase 6, web deploy

- `p6-web-deploy`: the release workflow builds the web site, plays it from a
  subfolder behind `python3 -m http.server` (no server code) in the smoke
  test, and packs `root-cause-vX.Y.Z-web.zip` into the draft release.
  Verified: the PR's release dry run. Nothing hosted. Next: `p6-trailer`.

## 2026-12-22: phase 6, packages

- `p6-packages`: `root-cause-tui` renamed `root-cause`; core, ui, root-cause,
  ssh publishable (0.1.0, keywords, readme). `package-managers.py` writes a
  Homebrew formula and Scoop manifest from SHA256SUMS. Verified: `cargo
  publish --dry-run --workspace` lists all four; Scoop schema locally; brew
  style and audit in the PR's dry run. Nothing published. Next: web deploy.

## 2026-12-22: phase 6, release

- `p6-release`: a tag `vX.Y.Z` builds both binaries for five targets into a
  draft release with `SHA256SUMS`; a dry run on PRs that touch it. Version
  0.1.0; license files added. Verified: the PR dry run on all five targets.
  The test-tag run (`vX.Y.Z-test.1`) waits for the owner, so `passes` stays
  false. Next: `p6-packages`.

## 2026-12-22: phase 6, balance

- `p6-balance`: `root-cause-sim --report FILE...` reads history and summary
  files and prints the bot's report per level and role; bot and players share
  `report::render`. Verified: fixture files against hand counts (a run in both
  files counts once), same format test. Next: `p6-release`.

## 2026-12-22: phase 6, telemetry

- `p6-telemetry`: opt-in run summaries (ten fields, no name, key or path),
  asked once after the first finished run, `share` in options; kept in
  `telemetry.jsonl` or browser storage; `COLLECTOR` is empty, so nothing is
  sent. Verified: exact-field test, destination off or with no address, one
  question then none. Next: `p6-balance`.

## 2026-12-22: phase 6, staging

- `p6-staging`: depth 0, a fixed floor offered after the first role pick
  (`t` on the title any time): walk, a NullPointer, a Hotfix, a Malware to
  throw, the stairs. Hints after five turns without progress; a death restarts
  it. Verified: bot clears it on every role, a scripted new player using only
  hinted keys reaches depth 1. Next: `p6-telemetry`.

## 2026-12-22: phase 6, first run

- `p6-first-run`: `--help` and `--version` on every binary print and exit 0;
  the title greets a first-time player on the status line until their first
  run starts, saved as `welcomed` in the options file. Verified: help
  snapshots, version tests, a greeting test. Next: `p6-staging`.

## 2026-12-22: phase 5, leaderboard

- `p5-leaderboard`: the SSH server with `--data` keeps a daily board; a name
  per key, the first daily counts, every run replayed before it is ranked,
  Board on the title to watch them. Verified: forged results refused, two
  keys through the server. Next: owner check of phase 5.

## 2026-12-22: phase 5, severity

- `p5-severity`: SEV4 to SEV1, each a rule on top of the last; a win opens
  the next, chosen with left and right in the picker; daily stays SEV4.
  Verified: rule tests, golden replays unchanged, bot per level 5.4%,
  1.6%, 0.2%, 0.03%. Next: `p5-leaderboard`.

## 2026-12-22: phase 5, codex

- `p5-codex`: a page per bug and item, opened when first seen, `c` in a
  run, on the title and in the picker; kept beside the keys, in the browser
  and per SSH key. Verified: unit and screen tests. Next: `p5-severity`.

## 2026-12-22: phase 5, daily

- `p5-daily`: Daily on the title plays the UTC day's dungeon; the first try
  of the day counts once a role is picked, later ones are practice and say
  so everywhere. Verified: seed per day, first-try rule, SSH clock.
  Next: `p5-codex`.

## 2026-12-22: phase 5, history

- `p5-history`: the last 200 runs with replays, `h` on the title or in the
  picker to list, watch or replay a seed; saved beside `keys.conf`, in the
  browser's storage, and per SSH key with `root-cause-ssh --data DIR`.
  Verified: unit, screen and SSH session tests. Next: `p5-daily`.

## 2026-12-22: phase 5, score

- `p5-score`: wins rank first, then points (depth, kills, fixes, a win
  bonus less the turns); `docs/product/scoring.md`. Kills now counted by the
  game, not from the capped history. Verified on golden runs. Next:
  `p5-history`.

## 2026-12-22: phase 5, replays

- `p5-replay`: every run can be written as a replay and watched (pause,
  step, speed); `r` on the end screens, `--replay FILE` in the terminal,
  which also saves each finished run. Verified: four golden bot replays
  play to their end, round trips, another rules version refused.

## 2026-12-22: phase 5, seeds

- `p5-seeds`: seeds show as codes (`KQ3M-7XTA`, Crockford base 32, look-alikes
  read the same); `--seed CODE`; `s` in the role picker types one. Verified:
  round trips, picker test, SSH session test and web smoke type a code.
  Next: `p5-replay`.

## 2026-12-22: phase 5 approved

- The owner looked at the phase 4.5 gallery and approved phase 5 (PR #43),
  all eight features with the plan's defaults; they join `features.json`
  as `p5-*`. Phase 4.5's Result is filled in. Next: `p5-seeds`, then
  `p5-replay`.

## 2026-12-21: phase 4.5, gallery

- The owner chose a crafted ASCII look after seeing mockups, and approved
  phase 4.5 (PR #44). `scripts/gallery` draws 13 fixed screens as PNG, and
  the same screens at a base ref side by side; CI checks every screen is
  reached. `p45-gallery` passes. `p45-style`: the style doc, per-layer
  colors on walls and floors, and a crafted/plain look option. `p45-walls`:
  joined walls per layer. `p45-floors`: seeded floor texture and special
  tile glyphs. `p45-lighting`: warm glow behind the floor, glowing stairs,
  cold and sparse memory. `p45-panel`: framed side panel, HP bar, stack
  track, pips, wrapped plans, Root Cause portrait. `p45-title`: title screen
  with menu by key and mouse. `p45-screens`: framed death and win screens,
  a card naming each new layer. `p45-motion`: sweep, dissolve, glitch,
  shimmer, scrolling title. Phase 4.5 is built; it closes on the owner's
  look at the gallery.

## 2026-12-21: phase 4, balance

- Bot reports deaths by depth and turns per win. A new depth heals 3 HP,
  Stack Overflow softened, Backend +3 HP instead of +5. Verified: 1,000
  seeds per role, plain and exploring, 0 stuck; exploring wins 2.9 to 8.0%
  by role. Numbers in the plan's Result. Next: owner playtest.

## 2026-12-21: phase 4, boss

- The Root Cause on depth 8 (no stairs): symptoms, a six-turn exposed window,
  three fixes win; the win screen shows the stack you unwound. Verified: boss
  rule tests, a scripted win, win screen snapshot; bot 34/1000 (Backend 135,
  SRE 75, Data 40), 0 stuck. Next: balance.

## 2026-12-21: phase 4, roles

- Four roles with a kit and a skill on a 30-turn cooldown; a role picker
  on terminal, SSH and web. Verified: a test per skill and per kit, picker
  tests and snapshot, SSH and web smoke pick a role, bot plays each role
  with 0 stuck over 1000 seeds. Next: the boss.

## 2026-12-21: phase 4, items

- Seventeen items, two equipment slots (tool, wear), three new packages.
  Verified: one test each, packages still unknown until installed or
  identified, bot 42/1000 and explore 1/1000 with 0 stuck. Next: roles.

## 2026-12-21: phase 4, bestiary B

- Eight more bugs, Legacy Code (unkillable) among them, and the tangle tile.
  Timeout doors never strand the player now. Verified: one rule test
  each, bestiary updated, bot 59/1000 and explore 3/1000 with 0 stuck.
  Next: items.

## 2026-12-21: phase 4, bestiary A

- Eight new bugs (Stack Overflow, Timeout, Merge Conflict, Priority
  Inversion, Spinlock, Buffer Overflow, Garbage Collector, Bit Rot).
  Verified: one rule test each, bestiary updated, bot 20/300 and explore
  0/300 with 0 stuck. Next: bestiary B.

## 2026-12-21: phase 4, threat budget

- Bugs spawn from a per-depth budget; one in four depths from 2 down tries
  to add one bug from deeper (when a deeper kind exists), announced and
  marked. Verified: budget and
  announcement tests over 60 seeds per depth, marker test, reseeded UI
  tests; bot 18/100, explore 0/100. Next: bestiary A.

## 2026-12-21: phase 4, Database transactions

- Walled-in Database rooms lock while you fight inside and commit when the
  bugs are gone; the bot hunts the last bug when locked in. Verified: lock
  test, 1,000 seeds per layer (outlines only walls and doors), bot 67/300
  and explore 11/300, 0 stuck. `p4-layers` passes. Next: threat budget.

## 2026-12-21: phase 4, doors

- `core::door`: rate-limited doors on the API Gateway, timeout doors on
  Services; shut doors block movement and sight; look, log and sidebar say
  how long. Verified: door tests, 1,000 seeds per layer with timeout doors
  shut, bot 72/300 and explore 7/300, 0 stuck. Next: Database locked rooms.

## 2026-12-21: phase 4, conveyors and Kernel space

- Queue lanes carry riders a tile a turn (crossings at shafts); Kernel space
  hurts all but root; walks keep off both; the bot skips absent bugs.
- Verified: hazard checks on 1,000 seeds per layer; bot 246/1000, explore
  30/1000, 1 stuck. Next: the door hazards.

## 2026-12-21: phase 4, eight layers (part 1)

- Eight depths, one per layer, each with its own generator; vaults (skipped
  where one would cut the level off); layer name and tint in the UI.
- Verified: 1,000 seeds per layer (connected, walled, rooms open), one map
  snapshot per layer; bot 21/100, explore 2/100, 0 stuck (the explore bot
  now breaks a block on seen stairs instead of pacing). Balance is p4-balance.
- Next: per-layer hazards (part 2).

## 2026-12-20: phase 3 merged

- PRs #24 to #29 merged in order after #23; plan Result filled in. Review
  fixes on the way: one effect per tile per action, help and options drawn
  over the end screen, unreadable settings files left alone, atomic saves.
- Verified on main: bot 78/100 (explore 39/100, 0 stuck), bench `--check`.
  Next: owner playtest, then phase 4.

## 2026-12-20: phase 3, accessibility

- `o` options: motion (reduced holds hit marks still and drops the rest),
  speed (slow/normal/fast effects and walks), colors (standard,
  deuteranopia-safe, high contrast; each in 24-bit, 256 and 16 colors).
  Saved to `options.conf` beside the keys file, or browser storage.
- Verified: palette snapshots per scheme and terminal, still-mark and speed
  tests, save/load tests; tmux run kept `colors = deuteranopia` on restart.

## 2026-12-20: phase 3, keys and help

- `ui::Keymap`: every binding and its keys; `?` lists them and rebinds one
  (a key with another meaning is refused). Saved to a keys file (terminal),
  browser storage (web); the status line hints follow the keymap.
- Verified: round-trip, conflict and bad-file tests; help snapshot; rebind
  in tmux wrote `east = w right` and `w` moved east.

## 2026-12-20: phase 3, look and mouse

- `;` look cursor and mouse hover describe a tile (who, plan, HP, item,
  fire); a click walks there or hits next to you. Mouse decoded to one
  `ui::Mouse` from crossterm, SSH SGR reports and the browser window.
- Verified: description, look, hover and click tests; SGR decode tests; SSH
  e2e look; browser smoke hovers the player (CI). Core `step_to`.

## 2026-12-20: phase 3, auto-explore and travel

- `x` explores and `>` walks to seen stairs, a step a frame; any key, a bug
  or item in sight, or a hit stops it. Core `explore_step`/`stairs_step`
  route round whoever is in the way. Bot `--explore` mode added to CI.
- Verified: a test per stop rule; exploring bot 39/100, 0 stuck (the
  whole-map bot stays the balance baseline, 78/100).

## 2026-12-20: phase 3, lighting

- `ui::light`: the player's light falls off in four rings, fire warms and
  glows on the floor near it, each depth has a faint tint. Truecolor and
  256 colors (nearest xterm color); 16 colors unchanged. Stairs stay bright.
- Verified: brightness snapshot, glyphs identical lit or not, fire glow test;
  a move costs 1.5 KB in truecolor (was 0.5 KB), bench within budget.

## 2026-12-20: phase 3, juice

- Thrown items fly, NullPointers leave a trail, dying bugs and breaking
  packages burst, fire flickers, the @ blinks and the map tints red when hurt
  (edges pulse over SSH and in 16 colors). Particles use the cosmetic stream.
- Verified: a test per effect, effects-on/off runs identical, bench (SSH
  pulse 650 B), bot 78/100, tmux run of seed 24 shows and clears the tint.

## 2026-12-20: phase 3, animation layer

- Owner approved the phase 3 list. `ui::fx`: effect queue on a front-end
  clock (30 fps, 20 over SSH), skipped by any key; first effect a hit flash.
- SSH draws effect frames from a timer through one ordered writer task.
- Verified: unit, session and SSH tests; bench `--check` in CI (flash 60 B).

## 2026-12-19: phase 2, Fork Bomb and Zombie Process; phase 2 built

- Fork Bomb copies itself every 5 actions (cap 6); Zombie Process rises unless
  reaped with `r`. All seven phase 2 features pass their verify steps.
- Verified: a test per mechanic; bot 76/100, no stalls. Next: owner playtest.

## 2026-12-19: phase 2, Race Condition and Deadlock

- Pairs from depth 4: Race Condition twins (the survivor speeds up for good),
  Deadlocks (stuck while next to each other). Softer Heisenbug hits.
- Verified: a test per mechanic; bot 79/100 with deaths spread over seven kinds.

## 2026-12-19: phase 2, Heisenbug, Off-by-one, Flaky Test

- Three bugs from depth 3; sight now refreshes before bugs act, so a
  Heisenbug freezes the moment it's seen. Bot corners Off-by-ones.
- Verified: a test per mechanic; bot 90/100 (deaths mostly Heisenbugs).

## 2026-12-19: phase 2, noise and stealth

- Noise carries steps around walls; half the bugs start asleep (`z`) and wake
  to footsteps within 2, fights, landings or hits. NullPointers hunt noises.
- Verified: core tests (earshot, walls, landing, hunting), z snapshot; bot 97/100.

## 2026-12-19: phase 2, fire, fog and flood

- Per-tile fire, fog and flood fields updated once a turn; legacy floor burns.
- Malware starts fire; new packages memory dump (fog) and data migration (flood).
- Verified: field tests, interaction and UI snapshots; bot 98/100. Next: stealth.

## 2026-12-19: phase 2, throwing

- `t` opens the inventory, then a cursor (starts on the nearest bug in
  sight) with the flight path drawn; Enter, `t` or `f` throws. Items fly on a
  Bresenham line, stop at the first creature (1 damage) and land; packages
  shatter and work on everyone within one tile, and identify if seen.
- Haste and slow moved onto every entity. Verified: unit tests (landing,
  bonk, blast radius, slowed bug moves half as often), key tests, tmux.

## 2026-12-19: phase 2, packages

- Six packages with per-seed hash names (`pkg-0320`): hotfix, rollback, cron
  job, and malicious malware, cryptominer, dependency confusion. Installing
  one or asking the rubber duck identifies its kind for the rest of the run.
  Malware never kills; a summoned NullPointer waits a turn before it hits.
- Verified: unit tests per effect, names per seed, identification across
  depths, haste and slow by counting bug moves; key-driven duck test; tmux.

## 2026-12-19: phase 2, items

- Items on the floor (`c` coffee, `$` sudo, `?` log file, `/` rm -rf), a
  10-slot inventory, `g` pick up, `i`/`a` use, `d` drop; rm -rf asks for a
  direction and never deletes the map edge. `ui::Play::key` owns menu modes,
  so all front ends share them; Esc closes a menu instead of quitting.
- Verified: unit tests per item, one scripted run using all four, a key-driven
  menu test, tmux run (seed 42 log file). Bot: 98 of 100 won.

## 2026-12-19: phase 2, Dijkstra maps

- `core::dijkstra`: integer distance fields (diagonal = 1) from weighted
  goals, `downhill` with deterministic ties, and Brogue's flee rule as -6/5.
  Memory Leaks now grow along the walking route to the player. Tried
  NullPointers hunting by that field: bot wins fell from 98 to 57, so that
  waits for the balance pass after the playtest.
- Verified: unit tests (walls, desire, flee into open space), bot 100 seeds.

## 2026-12-19: phase 1, full run

- Five depths; the last stairs win ("process exited with code 0"). Death
  shows the run's history as a stack trace, hits folded per bug. `sim` bot
  plays 100 seeds in CI: 98 won, 2 died, 0 stalled (it knows the map).
- Fixed on the way: a Memory Leak spawned on the stairs blocked runs forever.
  Next: owner's three-player playtest (feature p1-core-loop, verify step 2).

## 2026-12-19: phase 1, three bugs and telegraphs

- NullPointer (charge, announced blink, hit) and Memory Leak (speed 50,
  grows blocks towards the player, blocks freed on death). `Game::intent`
  gives every bug's next action; the view marks it with a glyph per plan and
  a sidebar names it in words. Bug-on-bug fights out of sight stay unlogged.
- Verified: unit tests per bug, sidebar snapshot (seed 87), tmux: seed 464
  NullPointer charges, announces `*`, blinks, hits. Next: depths, death screen, bot.

## 2026-12-19: phase 1, turns and combat

- Energy scheduler (Nystrom, cost 100), integer HP, bump combat rolled on the
  Combat stream, death ends the run. First bug: Infinite Loop walks its
  room's edge and hits whatever is on its next tile, bugs included.
- `ui::Play` session (log with "x3" folding, restart on any key after death)
  shared by tui, SSH and web; status line shows HP. Verified: unit tests,
  400-action reproducibility on 20 seeds, tmux fight. Next: telegraphs.

## 2026-12-19: phase 1, field of view

- `core::fov`: Albert Ford's symmetric shadowcasting with exact integer
  slopes (no floats), radius 10. `Game` keeps what is visible now and what
  was seen on this depth; the view dims remembered cells, hides the rest,
  and draws entities only when visible.
- Verified: symmetry checked on 6 generated levels for every sampled pair;
  walls block; radius limits; tmux run. Next: scheduler and combat.

## 2026-12-19: phase 1, map generation

- `core::mapgen`: BSP rooms, L corridors joining siblings, 3 extra loops,
  stairs in the room farthest to walk from the start; 80x40 levels.
- `Game::new_run(seed)` and `Action::Descend` (`>`); front ends start real
  runs with a fresh seed (`--seed` to pin one). Tests: 300 seeds fully
  connected, walls on the border, seed 42 snapshot. Next: field of view.

## 2026-12-19: review follow-ups

- From the PR #5 review: `Game::rng()` removed (random state changes only in
  `apply`); host key created exclusively, a racing first start loads the
  winner's key; `ssh-latency.py` gives its pty a real 80x24 size.
- The first latency run had a 0x0 pty, so it timed empty frames; re-measured:
  median 5.5 ms, p95 6.3 ms. Still open: SSH output to a client that never
  reads can queue frames; bound it before a public server (phase 5).

## 2026-12-19: render budget

- `cargo bench -p root-cause-tui --bench render`: full 80x40 truecolor change
  0.96 ms and 110 KB; one move 34 us and 119 bytes; screen shake 58 us, 2.9 KB.
  tmux parses the worst case in 3.9 ms.
- Decision 0007: 30 fps local and web, 20 over SSH, 4 ms CPU per frame, SSH
  frames under 8 KB. `p0-render-budget` passes.

## 2026-12-19: web walk

- `web` crate: Ratzilla 0.3 DOM backend, shared `GameView`; keys read on the
  window (Ratzilla drops its grid key handler on resize). `scripts/build-web.sh`.
- Verified `p0-walk-web`: wasm32 build and clippy in CI; headless Chrome
  (`scripts/web-smoke.cjs`, CI run 50468641750): `l` moved `@` (53,11) to
  (54,11), turn 1 shown, keys still work after a resize; screenshots uploaded.

## 2026-12-19: SSH walk

- `ssh` crate: russh 0.66 (ring backend), one `Connection` handler and game
  per connection, no login, byte-to-key decoder, host key kept on disk.
- Verified `p0-walk-ssh`: OpenSSH 9.6 `ssh -p 2222` in tmux: game shown,
  moved, resized, `q` closed cleanly; loopback e2e test in CI. Latency via
  `scripts/ssh-latency.py`, 300 keys, release, 80x24: median 5.5 ms, p95 6.3 ms.

## 2026-12-19: local walk

- Core: `Pos`/`Dir`, `Map` (text maps), `Game::apply(Action) -> Vec<Event>`,
  entities in a slotmap. New `ui` crate (decision 0006): `GameView`,
  palette with truecolor/256/16 fallback, shared keymap. `tui` runs it.
- Verified `p0-walk-local`: insta snapshots of TestBackend before and after a
  move; real run in tmux 80x24: moved, resized to 50x12 and 30x8, quit clean.
- Next: `p0-walk-ssh`.

## 2026-12-19: RNG and determinism guard

- `core::rng`: four ChaCha8 streams (mapgen, combat, AI, cosmetic) on one key
  from SplitMix64; our own unbiased `below`, `range_inclusive`, `chance`.
- Golden test pins 16 values per stream for seed 42; green on Linux, macOS
  and Windows CI (PR #4), so `p0-rng` passes. Guard proven: HashMap, f64, env::var and
  seed_from_u64 in core each fail clippy citing decision 0004.
- Next: `p0-walk-local`.

## 2026-12-19: workspace

- Added the Cargo workspace: `core`, `tui` (binary `root-cause`), `ssh`, `web`,
  `sim`; MSRV 1.89 (russh 0.66 needs it), `unsafe_code` forbidden.
- Verified `p0-workspace` by hand: `cargo build --workspace` ok; `cargo tree -p
  root-cause-core` has no forbidden crate. New `scripts/check-core-deps.sh`
  (in check.sh and CI) fails if one appears; proven by adding crossterm to core.
- `p0-ci-rust`: all three OS green on PR #2; throwaway PR #3 with a
  `needless_return` failed clippy on all three. Next: `p0-rng`, the guard.

## 2026-12-19: harness

- Added the agent harness: AGENTS.md, CLAUDE.md, docs map, decisions 0001 to
  0005, plans and features.json, skills, subagents, hooks, harness self-check.
- Verified: `scripts/check.sh` passes; the harness CI job was green on PR #1.
  Review fixes: typed feature checks, one decision state per record, stable
  friction states, `session-start.sh --strict` fails CI on unusable guidance.
- Owner decision: agents, not the owner, run improve-harness and audit-harness;
  `scripts/harness-status.py` (called by session-start) says when either is due.
- Next: `p0-workspace`.
