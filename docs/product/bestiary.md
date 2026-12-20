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
| Stack Overflow | Every melee blow it takes stacks a frame; the last overflows onto everything next to it | combat, range | built (p4-bestiary-a) |
| Timeout | Counts down while it chases; at zero hits everything within two tiles | telegraph, positioning | built (p4-bestiary-a) |
| Merge Conflict | Copies the player's steps the other way round | movement, hazards | built (p4-bestiary-a) |
| Priority Inversion | Acts only on turns the player hits something else | scheduler, combat | built (p4-bestiary-a) |
| Spinlock | Holds a walking player in place for a turn; the step after is free | actions | built (p4-bestiary-a) |
| Buffer Overflow | Its blows carry on to the tile behind the target | combat, positioning | built (p4-bestiary-a) |
| Garbage Collector | Eats items, leaked blocks and defunct zombies; fights only when cornered | items, AI | built (p4-bestiary-a) |
| Bit Rot | Walls next to where it walks rot into legacy floor | map, fire | built (p4-bestiary-a) |
| Kernel Panic | Below half health, panics a turn later and hits everything in sight, once | telegraph, FOV | built (p4-bestiary-b) |
| Daemon | Unseen until next to the player; walks towards the last noise it heard | FOV, noise | built (p4-bestiary-b) |
| Thundering Herd | A sleeping group; when one wakes, all wake | sleep, noise | built (p4-bestiary-b) |
| Load Balancer | Damage it takes is shared evenly with the bugs near it | combat, positioning | built (p4-bestiary-b) |
| Regression | When it dies, the last bug the player killed on this depth comes back | spawning, kill order | built (p4-bestiary-b) |
| Spaghetti Code | Tangles the floor it leaves; a tangle takes two turns to step onto | map, movement | built (p4-bestiary-b) |
| Cache Poisoning | Turns known items on the floor back into unknown packages | items, identification | built (p4-bestiary-b) |
| Legacy Code | Cannot be killed; avoid it or refactor it with a rare item | items, movement | built (p4-bestiary-b); refactor comes with p4-items |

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

## As built in phase 4, bestiary A

Bugs now spawn from a per-depth threat budget (`Kind::spawn`: first depth,
cost, weight); one depth in four from depth 2 gets one bug from up to two
depths deeper, announced on arrival and underlined.

- Stack Overflow `S` (depth 3): 16 HP, weak blows. Every melee blow it takes
  stacks a frame (shown in the sidebar); the fourth overflows and hits
  everything next to it for 4, even if that blow kills it, then it starts
  again. Throw things at it,
  or lead it into fire.
- Timeout `T` (depth 3): chases with a countdown (6 turns, ticking once a
  turn), shown in the sidebar and in Look (`;`). The turn before it goes
  off is telegraphed: the sidebar says so, and if you are within reach your
  `@` turns inside out, sidebar or not. Then it hits everything within two
  tiles for 5 and starts again. It never hits otherwise, and hitting it
  resets nothing.
- Merge Conflict `X` (depth 4): doesn't chase. Each step you take, it takes
  the other way round, so walls stop it and you can walk it into fire.
  Hits when next to you.
- Priority Inversion `P` (depth 4): 3 to 5 damage, but it acts only on turns
  you hit something else. Fight it alone and it never moves.
- Spinlock `L` (depth 5): next to it, a step after a step fails: it holds
  you in place for a turn, and the step after that is free. Waiting or
  hitting something frees the next step too.
- Buffer Overflow `V` (depth 5): its blows carry on to whoever stands behind
  the target, in the same line.
- Garbage Collector `G` (depth 6): walks to the nearest item, leaked block or
  defunct zombie and eats it (`$` marks the tile). Next to you it backs
  away; it fights only when cornered.
- Bit Rot `W` (depth 7, more common): walls next to each tile it walks onto
  rot into legacy floor one time in three, never the map's edge.

## As built in phase 4, bestiary B

- Kernel Panic `K` (depth 5): 10 HP. The first time it drops below half
  health it starts to panic ("panicking, goes off in 2"); a turn later it
  hits everything it can see for 4, bugs included, then fights on as before.
  The turn before, your `@` turns inside out if it can see you. Fog blocks
  its sight like yours. Finish it in one go, or get out of its sight.
- Daemon `E` (depth 5): never drawn until it is next to you. It walks
  towards the last noise it heard, footsteps and fights included, and forgets
  it once it gets there. Move quietly, or make noise somewhere else.
- Thundering Herd `h` (depth 6): three weak ones that always start asleep,
  side by side. Wake one, by noise or a blow, and they all wake.
- Load Balancer `Q` (depth 6): damage it takes is split evenly between it and
  every bug within two tiles; it keeps the remainder. Catch it alone.
- Regression `U` (depth 6): when it dies, the last bug you killed on this
  depth comes back at once, awake, where it died or on a free tile next to
  it (not at all if there is none); it acts a turn later. Not a Zombie, an
  Infinite Loop, a pair or another Regression, and not a Fork Bomb past the
  cap. Kill it first.
- Spaghetti Code `J` (depth 6): the floor it leaves behind becomes a tangle
  `§`, which takes two turns to step onto, for everyone but it.
- Cache Poisoning `C` (depth 5): walks to items you know (anything but a
  package you haven't identified) and turns them into packages of a kind you
  haven't identified, so some are malicious (`?` marks the tile). A package
  you know to be malicious is left alone. It fights when next to you.
- Legacy Code `A` (depth 7): speed 50, and nothing kills it: blows and fire
  do nothing. Walk round it; it is slow enough to lose. It never spawns in a
  Database transaction room and never holds one shut. The refactor item
  (p4-items) will remove it.
