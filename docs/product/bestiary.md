# Bestiary

Pillar 6 applies: each bug must express a mechanic no other bug has. The
"Status" column is `idea` until a feature in `docs/plans/features.json` implements
it.

| Bug | Mechanic | Systems it touches | Status |
| --- | --- | --- | --- |
| Infinite Loop | Walks a fixed cycle; fully predictable; useful as a trap for other bugs | telegraph, pathing | built (p1-core-loop) |
| NullPointer | Blinks to a random tile in sight every few turns | telegraph, FOV | idea |
| Memory Leak | Grows by one tile each turn; slow but blocks corridors | map, movement | idea |
| Heisenbug | Only moves while outside the player's field of view | FOV | idea |
| Race Condition | Two copies act on the same tick; killing one empowers the other | scheduler | idea |
| Fork Bomb | Duplicates itself if not handled within a few turns | spawning | idea |
| Off-by-one | Always strikes one tile off its telegraphed target | telegraph | idea |
| Deadlock | Comes in pairs; adjacent pair freezes both | AI, positioning | idea |
| Flaky Test | Each turn has a 50% chance to exist | RNG, targeting | idea |
| Zombie Process | Rises after death until reaped with a dedicated action | actions | idea |
| Legacy Code | Cannot be killed; avoid it or refactor it with a rare item | items | idea |
