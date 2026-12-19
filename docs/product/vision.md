# Vision

Accepted by the owner on 2026-12-19 (see `docs/decisions/0001-concept-root-cause.md`).

## Premise

3 AM, production is down. You are a debug process descending the call stack,
layer by layer, to find the root cause: Frontend, API Gateway, Services,
Message Queue, Database, Kernel, Legacy, and at the bottom, the Root Cause.
Each layer has its own map generator, palette, and signature system.

## What kind of game it is

A classic roguelike at its core: turn-based, grid-based, permadeath,
procedurally generated, item identification, deep interacting systems. It
borrows two things from modern roguelites: respect for the player's time
(a winning run in 30 to 45 minutes, restart in under 5 seconds) and reasons to
play again (seeds, daily dungeon, codex). It does not borrow permanent power
upgrades between runs.

## Design pillars

Every feature must serve at least one pillar and break none.

1. **Every turn is a small puzzle.** Monsters telegraph their next action. The
   player always has the information to make a good decision.
2. **Death is your fault.** No death from something the player could not have
   known. Big threats are signposted. The death screen explains the chain of
   causes.
3. **Systems talk to each other.** Few systems, many interactions. Success is a
   player retelling a story like "I lured it into the fire."
4. **Readable in one second.** Glyph, color and position all carry meaning.
   Nothing is conveyed by color alone.
5. **Respect the player's time.** Fast restart, auto-explore, no grinding.
6. **Humor serves mechanics.** A bug only enters the game if its mechanic
   differs from every bug already in it.

## Signature ideas

- **Unidentified packages** replace unidentified potions: `pkg-7f3a` might be a
  useful library or a malicious one. A rubber duck identifies.
- **Three environment systems:** production fire spreads over legacy tiles,
  memory fog blocks sight, data flood douses fire but slows movement.
- **Death writes a postmortem:** a stack trace of the run's causal chain and a
  shareable `postmortem.md`.

## Not in scope (for now)

- Real-time combat, multiplayer play (spectating over SSH may come later).
- Permanent stat upgrades between runs.
- The "Âm Phủ" folklore setting; it is a candidate expansion after release.
