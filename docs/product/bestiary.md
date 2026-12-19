# Bestiary

Pillar 6 applies: each bug must express a mechanic no other bug has. The
"Status" column is `idea` until a feature in `docs/plans/features.json` implements
it.

| Bug | Mechanic | Systems it touches | Status |
| --- | --- | --- | --- |
| Infinite Loop | Walks a fixed cycle; fully predictable; useful as a trap for other bugs | telegraph, pathing | built (p1-core-loop) |
| NullPointer | Blinks to a random tile in sight every few turns | telegraph, FOV | built (p1-core-loop) |
| Memory Leak | Grows by one tile each turn; slow but blocks corridors | map, movement | built (p1-core-loop) |
| Heisenbug | Only moves while outside the player's field of view | FOV | built (p2-bestiary-10) |
| Race Condition | Two copies act on the same tick; killing one empowers the other | scheduler | built (p2-bestiary-10) |
| Fork Bomb | Duplicates itself if not handled within a few turns | spawning | built (p2-bestiary-10) |
| Off-by-one | Always strikes one tile off its telegraphed target | telegraph | built (p2-bestiary-10) |
| Deadlock | Comes in pairs; adjacent pair freezes both | AI, positioning | built (p2-bestiary-10) |
| Flaky Test | Each turn has a 50% chance to exist | RNG, targeting | built (p2-bestiary-10) |
| Zombie Process | Rises after death until reaped with a dedicated action | actions | built (p2-bestiary-10) |
| Legacy Code | Cannot be killed; avoid it or refactor it with a rare item | items | idea |

## As built in phase 1

- Infinite Loop `O`: walks the edge of its room, one tile per turn; hits
  whatever is on its next tile, other bugs and leaked blocks included.
- NullPointer `N`: charges for three actions, then announces a blink one
  action ahead: next to the player if it sees them, else somewhere within
  five tiles it sees. Hits when adjacent.
- Memory Leak `M`: speed 50; each action fills the free tile beside it or its
  blocks that is closest to the player with a leaked block `%` (3 HP, up to
  eight). Killing the leak frees every block. Appears from depth 2.

## As built in phase 2

The first three appear from depth 3, the rest from depth 4. Any bug may
start a depth asleep (`z`).

- Heisenbug `H`: walks the shortest way towards the player while the player
  can't see it, and freezes the moment it comes into view ("frozen while you
  watch"). Hits when adjacent, watched or not.
- Off-by-one `1`: hits the tile two steps away in a straight line, never the
  one next to it. The telegraph is honest about this: it shows the hit on the
  real target. Next to the player it backs off to two away in a line, so
  chasing it into a corner is how you get to hit it.
- Flaky Test `F`: after each of its actions it is there or not, at random.
  While it isn't, it is drawn faint, can't hit or be hit, and doesn't block;
  it can't come back onto a tile someone is standing on.
- Race Condition `R`: twins that start side by side and chase together. Kill
  one and the other runs twice as fast for the rest of the depth, so kill
  them together (a thrown package hits both) or the weaker one last.
- Deadlock `D`: a pair that starts in opposite corners of a room and chases
  hard. While the two stand next to each other neither can act, until one
  dies. Lead them into a corridor and they lock up behind each other.
- Fork Bomb `B`: sits still and copies itself onto a free tile next to it
  every five actions (`f` marks the tile one action ahead), up to six on a
  depth. 3 HP: kill it early.
- Zombie Process `Z`: chases the player. Killed, it lies defunct (drawn faint,
  walkable) and gets up with full health five actions later, unless the player
  reaps it with `r` from the tile or next to it. It can't rise while someone
  stands on it.

Telegraph glyphs (pillar 4: a glyph, never color alone): `+` step, `!` hit,
`*` blink, `~` leak. A bug about to hit the player turns the `@` inside out
instead. The sidebar (screens 70 columns or wider) names each bug in sight and
its plan in words.
