# Golden replays

Bot runs saved as replays (feature `p5-replay`). The sim's test
`golden_replays_play_to_their_end` plays each one and checks it ends as it
did: a check that the same seed and actions still make the same game.

A replay plays only under the rules version that made it, so a change that
bumps `RULES_VERSION` fails this test on purpose. Record them again, then put
the new ends (outcome, depth, turn) into the test:

```sh
cargo build --release -p root-cause-sim
S=target/release/root-cause-sim; G=crates/sim/golden
$S --explore --role frontend --first-seed 41 --runs 1 --record $G -v
$S --explore --role backend --first-seed 40 --runs 1 --record $G -v
$S --role sre --first-seed 3 --runs 1 --record $G -v
$S --first-seed 7 --runs 1 --record $G -v
```

A changed end with no change to the rules is a determinism bug
(decision 0004), not a reason to record again.
