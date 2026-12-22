# Scoring

A run's score lets runs be compared: on the end screens, in the history and
on the daily leaderboard. It never changes the game. The code is
`root_cause_core::score`.

## Ranking

Runs rank **wins first, then points**. A slow win beats any loss, however
many bugs the loss killed.

## Points

| For | Points |
| --- | --- |
| Each depth reached | 1,000 |
| Each bug the player killed | 100 |
| Each fix on the Root Cause | 2,000 |
| A win | 10,000, less one per turn the run took |

Kills are the bugs the game credits to the player, the same ones the end
screens count as terminated; the blocks a Memory Leak leaves do not count. The
Root Cause is fixed, not killed: its fixes score, and it is not counted as a
kill.

Examples: dying on depth 4 with 12 kills is 5,200. Winning in 1,073 turns
with 20 kills and the three fixes is 8,000 + 2,000 + 6,000 + 8,927 = 24,927.

At SEV1 the Root Cause takes four fixes, so a win there scores 2,000 more.
The history shows each run's severity beside its score, and the daily
leaderboard is always SEV4.

## Changing it

The formula is part of what players compare, so a change to it is an owner
decision.
