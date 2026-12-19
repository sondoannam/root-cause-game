# Execution Plan: Phase 2, Systems That Talk

Date: 2026-12-19

## Status

Active. The owner approved all seven features on 2026-12-19.

## Outcome

Situations nobody designed: the player lures a NullPointer into a production
fire, floods a corridor to slow a Memory Leak, or throws an unknown package
and learns the hard way that it was malicious.

## Features

| id | What | Verify |
| --- | --- | --- |
| `p2-dijkstra-ai` | Dijkstra maps for chase, flee and desire; bugs path around each other and corners | Unit tests on hand-made maps; bot sim shows no stuck bugs over 100 seeds |
| `p2-items` | Inventory (10 slots), pick up, drop, use; coffee, rubber duck, `rm -rf`, `sudo`, log file | Unit tests per item; a scripted run that uses each item |
| `p2-packages` | Unidentified packages named by hash (`pkg-7f3a`), shuffled per seed; some malicious; the rubber duck or using one identifies it | Same seed gives the same names; identification carries across depths |
| `p2-throwing` | Throw any item along a line; packages shatter and apply their effect in an area | Line and landing tests; a thrown package identifies itself when seen |
| `p2-environment` | Production fire (spreads on legacy floor, burns entities), memory fog (blocks sight, drifts, fades), data flood (slows, puts out fire) | Cellular rules unit-tested; fire plus flood plus fog interactions snapshot-tested |
| `p2-stealth` | Noise from actions; bugs sleep, wander or hunt; sleeping bugs show `z` | A bug out of earshot stays asleep; a thrown item wakes bugs near where it lands |
| `p2-bestiary-10` | Ten bugs: the three from phase 1 plus Heisenbug, Race Condition, Fork Bomb, Off-by-one, Deadlock, Flaky Test, Zombie Process (with a `reap` action) | Each bug's mechanic has a test; bot sims over 100 seeds without stalls |

Legacy Code waits for phase 4, since it needs the rare refactor item.

## Context

- `docs/product/vision.md` pillars 1 (telegraphs), 3 (systems talk), 4
  (readable in a second), 6 (a bug only if its mechanic is new).
- `docs/product/bestiary.md`; owner's planning document sections 1.3, 3A, 4.3.
- Decisions 0004 (determinism: integer rules, BTreeMap, seeded streams).

## Scope

In scope: the features above. Item and bug numbers live in Rust tables for
now; moving them to data files (RON) is its own step once the list settles.

Out of scope: animation (phase 3), the eight layers and the boss (phase 4).

## Approach

One pull request per step, each playable:

1. Dijkstra maps in `core::dijkstra` (integer distances, Brogue's flee rule:
   multiply by -1.2 as -6/5 and rescan). NullPointer and Memory Leak use it.
2. Inventory and the known items.
3. Unidentified packages and identification.
4. Throwing and shattering.
5. Fire, fog and flood as per-tile fields updated once per turn.
6. Noise and stealth.
7. Seven new bugs, one small PR each where the mechanic is large.

## Design Defaults (owner may change)

- Keys: `g` pick up, `i` inventory, `a` apply, `t` throw, `d` drop.
- Coffee heals 8. `sudo` doubles damage for 10 turns. `rm -rf` deletes one
  adjacent wall. A log file widens sight by 4 for 50 turns. The rubber duck
  identifies one package.
- Packages (eight effects, names shuffled per seed): hotfix (full heal),
  rollback (teleport), cron job (haste), memory dump (fog), data migration
  (flood), and three malicious ones: malware (fire), cryptominer (slow) and
  dependency confusion (summons a NullPointer). As built, slow and summon were
  kept from the packages step, so fog and flood came as two new packages.
- Fire does 3 damage a turn to whatever stands in it and burns for 5 to 8
  turns; it spreads only on legacy floor (a quarter of the rooms) and never
  starts under the player, and fire started this turn burns nobody until the
  next. Flood costs double energy to cross and removes fire; fog of density 2
  or more blocks sight and hides what is in it.

- Noise carries a number of steps around walls: a footstep 2, a fight 6, a
  thrown item landing 6, `rm -rf` 8. Half the bugs start each depth asleep and
  do nothing until a noise or a hit wakes them; waiting is silent. An awake
  NullPointer out of sight blinks towards the last noise it heard. Loops keep
  looping and Memory Leaks keep growing towards the player once awake.

## Risks And Recovery

- Interactions create exploits: the bot sims gain item use and report pick
  and death causes; fix rules, not symptoms.
- Per-turn field updates cost time: measure against the 4 ms frame budget
  (decision 0007); fields live in flat integer arrays.

## Progress

- [x] Owner approves the feature list.
- [x] Dijkstra maps.
- [x] Items.
- [x] Packages.
- [x] Throwing.
- [x] Environment.
- [x] Stealth.
- [x] New bugs.

## Validation

- Unit and snapshot tests per step; `scripts/check.sh`.
- Bot sims over 100 seeds after each step.
- Owner playtest: count emergent stories (roadmap fun measure).

## Result

All seven features built and verified by their tests (PRs #13 to #20 and the
Fork Bomb and Zombie Process PR). The bot wins about three runs in four over
100 seeds with deaths spread across most kinds, and never stalls. Waiting on
the owner's playtest (emergent stories) before this plan moves to completed.
