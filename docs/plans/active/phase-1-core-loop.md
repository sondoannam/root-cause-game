# Execution Plan: Phase 1, Core Loop (First Playable)

Date: 2026-12-19

## Status

Active

## Outcome

A complete run: five depths of generated maps, seen through symmetric
field of view, with three bugs that announce their next move, bump combat,
stairs down, a message log, and a stack-trace death screen with instant
restart. Same seed and keys give the same run.

## Features

`p1-core-loop`. Its second verify step (three fresh players) needs the owner;
the agent builds everything up to it and the headless bot (step one).

## Context

- `docs/product/vision.md` (pillars), `docs/product/bestiary.md`
- Decisions 0004 (determinism), 0006 (shared ui), 0007 (frame budget)
- Roadmap research: owner's planning document, sections 1.3 and 4.3

## Scope

In scope:

- BSP map generation with flood-fill connectivity and a few loops; stairs.
- Symmetric shadowcasting (Albert Ford); remembered tiles.
- Energy scheduler (Nystrom): actors with speed; player and bugs share
  `Action`.
- Bump combat with integer HP and damage; no XP (vision: power from items,
  which arrive in phase 2).
- Three bugs from the bestiary: Infinite Loop, NullPointer, Memory Leak, each
  showing its intent for the next turn.
- Five depths; descending the last stairs ends the run as a win for now.
- Message log with repeat collapsing ("x3").
- Death screen: the run's causal chain as a stack trace; any key restarts
  with a new seed.
- `sim` crate: headless bot that plays seeded runs.

Out of scope:

- Items, inventory, environment systems, Dijkstra maps (phase 2).
- Animation and juice (phase 3); the frame budget in decision 0007 stands.

## Approach

One pull request per step, each playable:

1. Map generation: BSP rooms and corridors, connectivity, loops, stairs;
   property tests (every floor tile reachable) and per-seed snapshots.
2. Field of view and memory, drawn in the shared view.
3. Scheduler, HP, bump combat, death, message log.
4. The three bugs and their telegraphs, with an intent sidebar.
5. Five depths, win, death screen, restart; the bot runs 100 seeds in CI.

## Design Defaults (owner may change)

- Player: 20 HP, attack 3 to 5. Bugs: low HP, distinct behaviour over stats.
- Telegraph: the tile a bug will hit or move to next turn is marked on the map
  and named in the sidebar; never by color alone (pillar 4).
- Turn order: player speed 100; Memory Leak 50 (acts every other turn).

## Risks And Recovery

- Telegraphs clutter the screen: keep one marker per bug, sidebar for detail.
- Mapgen dead ends: connectivity property test, extra loop corridors.

## Progress

- [x] Map generation.
- [x] Field of view.
- [x] Scheduler and combat (with Infinite Loop as the first bug, so there is
  something to fight).
- [x] Three bugs with telegraphs.
- [x] Depths, death screen, restart, bot.
- [ ] Owner playtest with three fresh players.

## Validation

- Unit, property and snapshot tests per step; `scripts/check.sh`.
- Bot: 100 seeded runs without panics (feature verify step one).
- Owner playtest with three fresh players (verify step two).

## Result

Built (PRs #7 to #11). The bot (`root-cause-sim`) knows the whole map and
rushes the stairs; on seeds 0 to 99 it wins 98, dies 2, never stalls. That
says the rules hold up, not that the balance is right: a human explores
blind. Balance waits for the playtest; the plan closes when the owner records
it.
