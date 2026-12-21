# Execution Plan: Phase 4, Depth And Content

Date: 2026-12-20

## Status

Approved by the owner on 2026-12-20 (all eight features, with the defaults
below). In progress.

## Outcome

A complete game you can win. A run goes down eight layers of the call stack,
each with its own map shape, colors and one signature hazard, and ends by
fixing the Root Cause at the bottom. There are 26 bugs and 30 items, four
starting roles, and depth is paced by a threat budget so that a big threat
never arrives unannounced. A winning run takes 30 to 45 minutes.

## Features

| id | What | Verify |
| --- | --- | --- |
| `p4-layers` | Eight depths, one per layer: Frontend, API Gateway, Services, Message Queue, Database, Kernel, Legacy, Root Cause. Each has its own generator (BSP, template grid, small-room BSP, lanes, cellular automata, drunkard walk, ruins, a hand-made arena), its own palette and one signature hazard; hand-made vaults can appear on any layer | Every layer over 1,000 seeds: connected, stairs reachable, no bug or item in a wall; a snapshot per layer; the bot still finishes |
| `p4-threat-budget` | Bugs spawn from a per-depth budget (each kind has a cost and a first layer). Now and then one bug from deeper down appears, and it is always announced on arrival and marked on the map | Budget tests per depth over many seeds; every out-of-depth spawn logs a warning and draws its marker |
| `p4-bestiary-a` | Eight new bugs (list below), each with a mechanic no other bug has | One rule test per bug; bestiary updated; bot sims never get stuck |
| `p4-bestiary-b` | Eight more, including Legacy Code, which can't be killed | Same as above |
| `p4-items` | Seventeen new items, and two equipment slots (tool and wear) so roles have a kit | One test per item; packages stay unidentified until used or identified |
| `p4-roles` | Four starting roles, chosen at the start of a run: Frontend, Backend, SRE, Data, each with its own kit and one skill on a cooldown | A test per skill; a role picker on all three surfaces; the bot plays each role |
| `p4-boss` | The Root Cause at depth 8 and the win: fixing it ends the run in a win screen with the run's stack of causes | Boss rule tests; a scripted win in a test; the win screen snapshot |
| `p4-balance` | A balance pass driven by thousands of bot runs per role | Bot reports per role and per depth; deaths spread across depths; numbers recorded in Result |

## Context

- Roadmap phase 4 in `docs/product/roadmap.md` and the owner's planning
  document: eight layers with distinct generators, the boss, 25+ bugs, 30+
  items, four roles, threat budget, signposted out-of-depth.
- Pillars in `docs/product/vision.md`: pillar 2 (death is your fault) drives
  the out-of-depth warning; pillar 6 (humor serves mechanics) is the bar for
  every new bug and item.
- Decision 0003: no permanent power between runs, so roles are a choice at
  the start, not an unlock.
- Decision 0004: all new randomness on the existing streams.

## Scope

In scope: the features above, playable on all three surfaces.

Out of scope: daily seeds, replays, leaderboard, codex and difficulty levels
(phase 5); depth 0 onboarding and releases (phase 6); the folklore expansion
(phase 7).

## Design Defaults (owner may change)

- **Run length:** eight depths, one per layer. Two depths per layer would
  push a run well past 45 minutes.
- **Win condition:** reach depth 8 and fix the Root Cause. Taking the stairs
  on depth 5 no longer wins.
- **The boss:** the Root Cause can't be hurt while its symptoms live. It
  calls up symptoms, bugs from the layers above, two at a time, each
  telegraphed a turn ahead. Clear them and it is open to hits for a few turns;
  three windows fix it. It never moves, so the arena is the puzzle.
- **Equipment:** two slots, tool (what you hit with) and wear (what protects
  you). No weight, no durability.
- **Roles:**
  - Frontend: starts with a log file and a rubber duck; skill: Hot Reload,
    swap places with a bug in sight.
  - Backend: the most HP and a mechanical keyboard; skill: Retry, the next
    hit lands twice.
  - SRE: fire extinguisher and a runbook; skill: Rollback, return to where
    you stood three turns ago with the HP you had then.
  - Data: two extra packages, already identified; skill: Query, see every bug
    on the depth for one turn.
- **Signature hazards**, one per layer:
  - Frontend: none, it teaches the basics.
  - API Gateway: rate limits; each room lets only so many moves through
    before its doors shut for a few turns.
  - Services: timeouts; some doors close when you take too long.
  - Message Queue: conveyor lanes that move whoever stands on them.
  - Database: locked rooms that open when every bug inside is dead.
  - Kernel: privileged tiles that hurt anything that isn't root.
  - Legacy: most floor is legacy, so fire spreads everywhere.
  - Root Cause: the arena.

### New bugs (pillar 6: each mechanic is new)

- **Stack Overflow:** every hit on it stacks a frame; the eighth overflows
  and hits everything next to it. Kill it from range or with fire.
- **Timeout:** a countdown over its head; at zero it hits everything within
  two tiles. Hitting it resets nothing, so run or kill it fast.
- **Merge Conflict:** mirrors your moves the other way. You walk it into
  walls and fire.
- **Priority Inversion:** only acts on turns you attack something else.
- **Spinlock:** next to you, it holds you in place until you hit it or wait
  a turn.
- **Buffer Overflow:** its hits carry on to the tile behind the target.
- **Garbage Collector:** wanders and eats items on the floor, leaked blocks
  and defunct zombies. It only fights if cornered.
- **Bit Rot:** walls it touches turn to legacy floor that burns.
- **Kernel Panic:** below half health it hits everything in sight once.
- **Daemon:** unseen until it is next to you; it walks towards noise.
- **Thundering Herd:** sleeps in a group; when one wakes, all wake.
- **Load Balancer:** damage it takes is shared among the bugs near it.
- **Regression:** when it dies, the last bug you killed on this depth comes
  back.
- **Spaghetti Code:** leaves tangled tiles that take two turns to cross.
- **Cache Poisoning:** turns identified items on the floor back into
  unknown packages, some of them malicious.
- **Legacy Code:** can't be killed; walk around it, or refactor it with the
  rare refactor item.

### New items

- Equipment, tool: mechanical keyboard (+1 damage), laptop (hits two tiles
  in a line), fire extinguisher (puts out fire in front, also a weapon).
- Equipment, wear: hoodie (-1 damage taken), noise-cancelling headphones
  (quieter steps), rubber ducky shirt (identifies a package once per depth).
- Consumables: refactor (removes Legacy Code or turns legacy floor to
  floor), breakpoint (freezes every bug in sight for three turns), kill -9
  (kills one adjacent bug that isn't the boss), firewall (a wall for ten
  turns), profiler (shows the whole map), linter (identifies every package in
  sight), runbook (heals over five turns), pizza (heals and fills the next
  turn twice).
- New packages: patch (+2 max HP), telemetry (shows every bug on the depth),
  left-pad (malicious: drops one item from your inventory).

## Approach

One pull request per feature, in this order: layers, threat budget, bestiary
A, bestiary B, items, roles, boss, balance. Each one is playable and keeps
the bot finishing; the balance pass at the end sets the numbers, since every
earlier step moves them.

## Risks And Recovery

- Balance (the named risk): the bot runs thousands of runs per role after
  each step, and numbers stay in one table per kind so the balance pass edits
  data, not code.
- Scope: sixteen bugs and seventeen items is a lot. Each list is a default;
  any entry can be cut without touching the rest. The exit bar is 25+ bugs
  and 30+ items, so three bugs and none of the items are spare.
- Run length: if runs go past 45 minutes, maps on the middle layers shrink.
- The boss could be a wall: the scripted win test and the bot check that it
  can be beaten by each role.

## Progress

- [x] Owner approves the feature list and the defaults (2026-12-20).
- [x] p4-layers, part 1: `Layer` and eight depths; a map generator per layer
  (BSP rooms, a Spelunky-style room grid, queue lanes, cellular caverns,
  drunkard-walk tunnels, eroded legacy, a fixed arena); vaults; the layer's
  name and light in the UI. RULES_VERSION 1. Every layer checked on 1,000
  seeds: walled, all floor reachable, rooms open, vault loot reachable.
- [x] p4-layers, part 2a: Message Queue conveyors (with plain crossings at
  every shaft, so no walk has to ride one) and Kernel space (hurts all but
  the player under sudo; never on the way to the stairs, nothing spawns in
  it). Legacy's hazard came with its generator. RULES_VERSION 2.
- [x] p4-layers, part 2b: doors. API Gateway doorways are rate limited
  (three turns of traffic, then shut five turns once clear); up to three
  Services doors time out for good 150 turns after arrival, chosen so the
  stairs and every room stay reachable without them. RULES_VERSION 3.
- [x] p4-layers, part 2c: Database transactions. One or two chambers are
  walled in with a door in each opening; the doors lock while the player is
  inside with bugs and open once none is left. Never the start's or the
  stairs' chamber, and the walls cut nothing off. Every layer now has its
  hazard, so `p4-layers` passes. Bestiary note: an unkillable bug (Legacy
  Code) must never spawn in a transaction room.
- [x] p4-threat-budget: each kind has a first depth, a cost and a weight
  (`Kind::spawn`); a depth spends `1 + 3 × depth` on kinds that belong
  there; only failures in a row stop it. From depth 2, one time in four,
  the depth tries to add one single bug (never a pair) from up to two
  depths deeper, when such a kind exists and it finds room: announced on
  arrival, underlined in the danger color, and "deep" in the sidebar. With
  only phase 1 and 2 kinds that means depths 2 and 3; bestiary A and B add
  kinds down to depth 7. RULES_VERSION 5. Bot 18/100, explore 0/100:
  balance is p4-balance's job.
- [x] p4-bestiary-a: Stack Overflow, Timeout, Merge Conflict, Priority
  Inversion, Spinlock, Buffer Overflow, Garbage Collector, Bit Rot, each
  with a rule test, glyph, stack frame and sidebar line. RULES_VERSION 6.
  Bot 20/300, explore 0/300, 0 stuck.
- [x] p4-bestiary-b: Kernel Panic, Daemon, Thundering Herd, Load Balancer,
  Regression, Spaghetti Code (and its tangle tile), Cache Poisoning, Legacy
  Code, each with a rule test, glyph, stack frame and log line. Legacy Code
  never spawns in or holds a transaction room; the refactor item comes with
  p4-items. A Daemon is hidden from every view until it is next to you. The
  bot never fights Legacy Code and, when it paces over a few tiles (a Merge
  Conflict mirroring it), pushes through on the whole-map route for a while.
  It also fixes a soft lock from p4-layers: a timeout door that would cut
  the player off from the stairs stays open past its time. The bot also
  counts a long stretch with nothing new seen as stuck.
  RULES_VERSION 7. Bot 59/1000, explore 3/1000, 0 stuck.
- [x] p4-items: tool and wear slots (using a piece puts it on and swaps out
  what was there); keyboard, laptop, fire extinguisher; hoodie, headphones,
  rubber ducky shirt; refactor, breakpoint, kill -9, firewall (a new tile),
  profiler, linter, runbook, pizza; packages patch, telemetry, left-pad
  (malicious). One test each. RULES_VERSION 8. The bot doesn't use them yet;
  its pacing check widened (a Deadlock on a queue lane). Bot 42/1000, explore 1/1000, 0 stuck.
- [x] p4-roles: Frontend (log file, rubber duck; Hot Reload swaps places
  with a bug in sight), Backend (25 HP, mechanical keyboard; Retry lands
  the next blow twice), SRE (fire extinguisher, runbook; Rollback to three
  turns ago with that HP), Data (two identified packages; Query shows every
  bug for a turn). Skills cool down 30 turns, `s` uses them. Every surface
  opens with the role picker (`Play::choosing`), and asks again after each
  run with the last role first; `Play::new` and `Game::new_run` stay
  role-less for tests. The bot plays each role (`--role all`). RULES_VERSION
  9. Bot over 1000 seeds: Frontend 44, Backend 91, SRE 80, Data 38;
  exploring 1, 4, 3, 1; 0 stuck.
- [x] p4-boss: the Root Cause stands where depth 8's stairs would be, and
  there are none. The player arrives at full HP. Its cycle: pick two tiles
  2 to 4 away (shown as `◊`), call up a symptom on each a turn later, wait
  behind them (hitting anyone next to it), then stay exposed for six turns
  once they are gone. A hit while exposed is a fix; three win. Symptoms
  come from layers 1 to 3, then 5, then 7; never Legacy Code, Daemon,
  Regression, or Merge Conflict (it mirrors the player round the boss and
  neither can reach the other). Win screen lists the run's frames.
  `Game::skip_to` takes the stairs down for tests. RULES_VERSION 10. Bot
  over 1000 seeds: none 34, Frontend 34, Backend 135, SRE 75, Data 40;
  exploring 2, 6, 7, 0; 0 stuck. Of the runs that reach the boss, the
  plain bot wins about a third (34 of 119).
- [x] p4-balance: the bot reports deaths by depth and turns per win.
  Changes, each measured over 1,000 seeds per role: a new depth gives back
  3 HP (`DESCEND_HEAL`; with none, attrition decided most runs before the
  layers did); Stack Overflow 12 HP and overflow 3 (it was the top killer at
  every depth, 22% of deaths, once its killing blow overflowed too);
  Backend +3 HP instead of +5 (it won three times as often as Frontend).
  The bot routes a tile clear of Legacy Code and fetches symptoms that stand
  by the Root Cause, which ended its last two stuck runs. RULES_VERSION 11.

## Validation

- Unit and snapshot tests per feature; `scripts/check.sh`.
- Bot: whole-map and exploring runs over thousands of seeds per role; deaths
  by depth; turns per win.
- Owner playtest: win rate for experienced players between 5 and 15%; a win
  in 30 to 45 minutes.

## Result

Bot over 1,000 seeds per role, rules v11. "Whole map" walks straight to the
stairs it is told about; "exploring" plays like a player, with `x` and `>`.

| Role | Whole map | Exploring | Exploring, turns per win (median) |
| --- | --- | --- | --- |
| Frontend | 16.7% | 3.0% | 1,314 |
| Backend | 36.4% | 7.7% | 1,358 |
| SRE | 25.3% | 8.0% | 1,350 |
| Data | 18.0% | 2.9% | 1,386 |

Deaths by depth, exploring Frontend: 1: 0, 2: 1, 3: 31, 4: 223, 5: 225,
6: 276, 7: 166, 8: 48. The other roles look alike. No depth holds more than
about 30% of the deaths; depths 1 and 2 are the gentle start and almost never
kill. 0 runs stuck in 8,000. (A Flaky Test that blinked out can't come back
while someone stands on its tile, and it still shields the Root Cause; the
bot steps off it.)

Reading it: the bot fights everything in reach and uses only coffee, sudo,
reaping and the Backend and SRE skills. Frontend's Hot Reload, Data's Query
and identified packages, and most of the new items do nothing for it, so the
gap between roles is an upper bound (a Hot Reload rule for the bot made it
lose more). The plan's bar is 5 to 15% for experienced players; the
exploring bot averages 5.4%. The owner playtest decides the rest.
