# Execution Plan: Phase 5, Replayability

Date: 2026-12-21

## Status

Approved by the owner on 2026-12-22 (all eight features, with the defaults
below), after phase 4.5 closed. Built; waiting on the owner's check.

## Outcome

Reasons to come back. Every run has a seed you can share and a replay you can
watch. Once a day everyone gets the same dungeon, and an SSH server ranks the
day's runs, each one checked by replaying it. Between runs you keep a history
and a codex of what you have met, and winning opens the next severity level.
None of it gives a run more power (decision 0003).

## Features

| id | What | Verify |
| --- | --- | --- |
| `p5-seeds` | A seed as a short code (8 letters, e.g. `KQ3M-7XTA`) on the status line and the end screens; `--seed CODE` and a seed prompt in the role picker start that dungeon | Round trip code to seed and back for many seeds; picker test; the same code gives the same depth 1 on all three surfaces |
| `p5-replay` | Every run is saved as a replay (rules version, seed, role, severity, the actions). `--replay FILE` plays it back with pause, step and speed; the web and SSH can play one too | Golden test: a recorded bot run replays to the same outcome and turn; a replay from another rules version is refused with a clear message |
| `p5-score` | A score for comparing runs: depth reached, kills and fixes, a bonus for winning, fewer turns better among wins. Shown on the death and win screens | Score tests from scripted outcomes; the formula written down in `docs/product/` |
| `p5-daily` | The daily dungeon: a seed from the UTC date, the same for everyone. The first attempt of the day counts; later ones are practice and say so | Two days give different seeds; the same day gives the same seed on all surfaces; first-attempt rule tested |
| `p5-history` | Run history: the last 200 runs with date, seed, role, severity, outcome, depth, killer, turns and score, and their replays. `h` in the picker lists them; a run can be watched or replayed from its seed | History file round trip; list snapshot; kept beside `keys.conf`, in `localStorage` on the web, per SSH key on the server |
| `p5-codex` | "Documentation": a codex page per bug and item, opened the first time you see one, with what it does and how to deal with it. `c` in the picker and in a run | One page per kind; the unseen show as `???`; opening state saved like the history |
| `p5-severity` | Severity levels SEV4 (normal) to SEV1, Ascension-style: winning a level opens the next, and each adds one rule on top of the ones below | A rule test per level; the bot's win rate falls with each level; the level is on the status line, the end screens, the replay and the history |
| `p5-leaderboard` | The SSH server ranks each daily: players are known by their SSH key and a name they pick; only the first daily attempt on the server counts, and the server replays every run before it ranks it. Top runs can be watched | Server tests with two fake keys; a forged result fails the replay check; output to a slow client is bounded (the open risk from phase 0) |

## Context

- Roadmap phase 5 in `docs/product/roadmap.md` and the owner's planning
  document: seeds, daily dungeon, replays, SSH server with a daily
  leaderboard verified by replay, run history, codex, SEV4 to SEV1.
- Decision 0003: between runs only variety and knowledge unlock. The codex,
  history and severity levels are exactly that.
- Decision 0004: a run is its seed plus its actions, which is what makes
  replays and checking a leaderboard possible.
- Phase 0 progress notes an unbounded output queue for SSH clients that read
  slowly; it has to be bounded before any public server.

## Scope

In scope: the features above, on all three surfaces, and a server you can run
yourself (`root-cause-ssh --leaderboard DIR`).

Out of scope: hosting the server in public (an owner decision; see Risks),
telemetry, onboarding and releases (phase 6), mods and watching other players
live (phase 7).

## Design Defaults (owner may change)

- **Seed codes:** 8 characters from a 32-letter alphabet without look-alikes
  (no 0/O, 1/I/L), shown as two groups of four. A plain number still works
  for `--seed`.
- **Daily:** the seed comes from the UTC date, so it changes at 07:00 in
  Vietnam. The role is free, and the leaderboard shows it beside each run.
  One counted attempt per day; dying early is part of the day.
- **Score:** 1,000 per depth reached, 100 per kill, 2,000 per Root Cause fix,
  a 10,000 bonus for a win, then minus one per turn on a win only. Runs rank
  wins first and points second, so a slow win still beats any loss, however
  many kills the loss had.
- **Severity levels**, each on top of the ones below:
  - SEV4: the game as it is now.
  - SEV3: the threat budget is a quarter larger.
  - SEV2: a new depth heals nothing, and out-of-depth bugs come twice as often.
  - SEV1: the Root Cause needs four fixes, and its symptoms come three at a
    time.
  The daily is always SEV4, so everyone plays the same game.
- **Leaderboard identity:** your SSH public key, with a name you pick the
  first time (letters and digits, 3 to 16). No passwords, no email.
- **What counts:** only dailies played on the server. Uploading a replay of a
  local run is left for later: it needs a way to send a file and a way to stop
  someone from playing the day many times and uploading their best.
- **Storage:** plain files (one JSON line per run), no database.

## Approach

1. `p5-seeds`, then `p5-replay` (recording is cheap; everything after builds on
   it).
2. `p5-score` and `p5-history`.
3. `p5-daily`.
4. `p5-codex`.
5. `p5-severity`, with a bot run per level.
6. `p5-leaderboard` last, once replays and the daily exist.

One PR per feature, as in phase 4.

## Risks And Recovery

- **Running a public server:** costs, abuse and uptime. The server is built and
  tested here, but putting it on the internet is a separate owner decision
  (where, what domain, who pays). Until then it runs on `127.0.0.1`.
- **Replays break when rules change:** each replay carries the rules version
  and is refused, with a clear message, under another one. Old replays stay
  watchable only with the build that made them.
- **Many keys, many first tries:** a key is free to make, so the board's
  "first try counts" holds per key, not per person. Fine for friends on a
  local server; a public one would want more (an owner decision with
  hosting).
- **Saved files in a bad state:** history and codex files are read leniently;
  a broken line is skipped and reported, never a crash.

## Progress

- [x] Owner approval (2026-12-22).
- [x] `p5-seeds`: `core::seed` turns a seed below 2^40 into a code like
  `KQ3M-7XTA` and back; every front end draws fresh seeds through
  `seed::from_entropy`, so each new run has one. The status line, the
  death and win screens and the stack trace's `main::boot` show the code.
  `--seed` takes a code or a plain number (a number above 2^40 still works
  and shows as the number). In the role picker `s` opens a prompt: type,
  Backspace, Enter sets it, Esc leaves it; a code that does not read says
  why. Backspace is a new key on all three surfaces. Tested: 10,000 round
  trips, look-alikes, the picker against a session started from the same
  seed (same map, same start), `--seed CODE`, and the prompt over SSH and
  in the browser smoke test.
- [x] `p5-replay`: `core::replay` writes a run as text (format version,
  rules version, seed code, role, then the actions as short words like
  `mE`, `t2@12,5`) and reads it back, refusing unknown lines and another
  rules version with a message that says which. `Game` keeps every action
  it is handed, and says whether it is replayable (only runs from
  `Game::new_run`; hand-made maps, `skip_to` and test support are not).
  Watching (`ui::play::playback`): space pauses, `.` steps, `+` and `-`
  change the speed (x1 to x16), `q` leaves; game keys and clicks do
  nothing. The terminal saves every finished run to `replays/` beside the
  keys file and plays one with `--replay FILE`; on every surface, `r` on
  the death or win screen watches the run just ended. Golden replays: four
  bot runs (two wins, two deaths, three roles) in `crates/sim/golden`, with
  a README on recording them again; the sim gained `--record DIR`.
- [x] `p5-score`: `core::score` with the plan's formula, and runs rank wins
  first, then points (`Score` orders that way). The formula and examples
  are in `docs/product/scoring.md`. `Game` now counts kills and fixes
  itself: the win screen's "bugs terminated" counted the history, which
  keeps only the last 64 frames and counted the Root Cause too. The death
  and win screens show the score. Tested on the golden runs and on
  ordering.
- [x] `p5-history`: `ui::history` keeps the last 200 finished runs (date,
  seed code, role, severity, won, depth, killer, turns, score and the
  replay text), one JSON line each; a line that does not read is skipped
  and counted, and then the file is not saved over. `Play` records a run
  when the front end takes it (`take_finished_run(date)`, with the wall
  clock the core never reads) and hands the text to save once. `h` on
  the title (a new History item) or in the picker lists them newest
  first; Enter watches one, `s` plays its seed again, Esc goes back. The
  terminal keeps `history.jsonl` beside `keys.conf`, and its `replays/`
  folder now keeps the newest 200 files. The browser keeps it in local
  storage. The SSH server keeps it per key with `--data DIR`
  (`players/<key fingerprint>/history.jsonl`): it now turns down the
  "none" login so that a client with a key offers it, and lets a client
  without one in by keyboard-interactive with nothing to type. Tested:
  round trip, the 200 cap, broken lines, the screen, saving after a run
  over SSH, and an SSH session with a key that finds its runs.
- [x] `p5-daily`: `seed::daily(day)` mixes the UTC day (days since 1970,
  with a fixed salt) into a seed with a code, so the day's dungeon is the
  same on every surface and unrelated to the next day's. Daily is a new
  title item (`d`): it sets the day's seed and goes to the role picker,
  which says whether this try counts. The attempt counts from the moment a
  role is picked; the history keeps the days whose daily was started (the
  last 60), so a later try that day is practice: the picker, the status
  line, the log and the end screen say so, and its record in the history
  is marked. Front ends hand the wall clock to `Play::set_now`; the core
  still reads none. Typing a seed or replaying one from the history ends
  the daily. Tested: a seed a day for a year, all different; the first
  try counts and the next is practice; a typed seed is no daily; the next
  day; Daily over SSH from the server's clock.
- [x] `p5-codex`: `ui::codex` has a page for each of the 27 bugs and the
  30 items (each package kind its own page): what it does and how to deal
  with it, in a line or two. A page opens the first time the player sees
  the thing: a bug in sight, an item in sight or carried, a package once
  its kind is known. `c` (a new binding) opens the codex in a run; it is
  also on the title menu and in the role picker. Unopened pages show as
  `???`. Opened pages are kept like the history: `codex.txt` beside the
  keys, the browser's storage, per SSH key on the server; page ids this
  version does not know are kept. The first page to open says so in the
  log. The help screen's hint moved beside its heading so all 22 keys fit
  in 24 rows, and the title menu drops its gap on a 10-row screen to fit
  seven items. Tested: every page has words and its own id; saving keeps
  unknown pages; a recorded run opens the bugs it meets; the screen on the
  title, the picker and in a run.
- [x] `p5-severity`: `core::severity` has SEV4 (the game as before) to
  SEV1, each adding its rule to the ones below: SEV3 a threat budget a
  quarter larger, SEV2 no heal on a new depth and out-of-depth bugs twice
  as often, SEV1 a Root Cause that takes four fixes and summons one more
  symptom each time. The level is part of the game from its first turn, so
  it is in the replay (a `severity` line, left out at SEV4 so older replays
  still read) and in the history. Winning a level opens the next (the
  history keeps the highest won); left and right in the picker choose
  among the open ones, and the daily is always SEV4. The level shows in the
  picker, on the status line and on the end screens when it is not SEV4,
  and as a history column. Bot over 1,000 seeds per role and level (wins
  of 4,000): SEV4 216 (5.4%), SEV3 65 (1.6%), SEV2 9 (0.2%), SEV1 1
  (0.03%). Tested: a rule test per level; the golden replays, all SEV4,
  still end the same; wins open the next level; the daily stays SEV4.
- [x] `p5-leaderboard`: with `--data DIR` (or `--leaderboard DIR`) the SSH
  server keeps a board a day in `daily/<day>.jsonl`. A player known by
  their key picks a name the first time they choose Daily (letters and
  digits, 3 to 16, one per key, no two alike in any case; kept in
  `players/<id>/name.txt`). When their first daily of the day ends, the
  server plays the run again from its replay and ranks it only if the
  replay is that day's seed at SEV4 and ends exactly as the run says; it
  checks every entry again when it reads a day's file back. Later tries
  that day are practice, and a player without a key is told up front that
  their daily will not count. Board on the title (only where there is one)
  shows today and the last week's days with runs, wins first, then points,
  then whoever finished first; Enter watches a run. The output bound for a
  client that stops reading (4 MiB, phase 0's open risk) was already in
  place and tested. Tested: a forged score, a forged win, a cut replay,
  another day's seed, practice and a second entry are all refused; the
  file is checked again on reading; two keys over the server, a name taken
  in another case, a second try, a guest.

## Decisions

- 2026-12-21: hosting kept out of scope; it is an owner decision.
- 2026-12-22: seed codes use Crockford's base 32 (digits and letters but
  I, L, O, U). Dropping 0 and 1 as well leaves 31 characters, not 32, so
  instead the look-alikes are read as the same character when typed: `O`
  is `0`, `I` and `L` are `1`. A code typed from a screenshot always works.
  Digits alone are a plain seed number, except exactly eight digits, which
  are a code typed without its dash (`00000019` is `0000-0019`).
- 2026-12-22: at SEV2 only the small heal on each new depth goes; the full
  heal on reaching the Root Cause stays, so the last fight still starts
  whole. The owner can change this.
- 2026-12-22: the title menu built in phase 4.5 gets Daily, History and
  Codex items as those features land.

## Validation

- Unit and snapshot tests per feature; `scripts/check.sh`.
- Golden replays in CI: a few recorded bot runs must replay to the same end.
- Bot per severity level over 1,000 seeds.
- Owner check: play a daily on the local server from two terminals with two
  keys and see both on the board.

## Result

All eight features are in. Left for the owner: the check above (two
terminals, two keys, both on the board) and whether to host the server in
public. Known limits of the board as built: anyone can make another key for
another first try, and a board only ranks dailies played on that server.
