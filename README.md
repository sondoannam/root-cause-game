# Root Cause

A turn-based roguelike for the terminal. It is 3 AM, production is down, and
you are a debug process descending the call stack to find the root cause.
Bugs are monsters, and every bug is a mechanic: a Heisenbug only moves when you
are not looking at it, a Race Condition acts twice, a Memory Leak keeps growing.

Status: pre-alpha. Phases 0 to 3 are built: a full five-floor run with ten
bug types, items, fire, fog and flood, then effects, light, auto-explore, the
mouse, changeable keys and accessibility options. Waiting for playtests.

## Play

```sh
cargo run -p root-cause            # or: cargo run -p root-cause -- --seed KQ3M-7XTA
```

A whole run, recorded from one of the bot's replays, is in
[`docs/media/trailer.cast`](docs/media/trailer.cast): watch it with
`asciinema play docs/media/trailer.cast`. `root-cause-sim --cast FILE.rcr`
records any replay the same way.

There are no released builds yet. Once there are, each release will carry
archives for Linux, macOS and Windows, a Homebrew formula and a Scoop
manifest, and `cargo install root-cause` will work
([how releases are made](docs/product/releasing.md)).

The first time, the title says which key starts a run, and after you pick a
role the game offers staging: a quiet floor before depth 1 that shows how
to move, fight, use a package and throw one, with a hint on the status
line when you stall. Enter plays it, `s` or Esc skips it; `t` on the title
plays it any time. Every binary takes `--help` and `--version`.

Keys you change on the `?` screen are saved to `~/.config/root-cause/keys.conf`
(or `$XDG_CONFIG_HOME`, or `%APPDATA%` on Windows; `--keys FILE` picks
another), one binding a line, for example `explore = x`. The browser keeps them
in its storage; over SSH they last for the session.

`o` opens the options: reduced motion (no flashing or moving effects; a hit
stays marked until your next key), animation speed, and color schemes for
deuteranopia and high contrast. They are saved beside the keys
(`options.conf`) and in the browser's storage the same way.

After your first finished run the game asks once whether a summary of each
run may be shared to help balance it: the game and rules versions, seed,
role, severity, how it ended, depth, killer, turns and score, with no name,
key or path. The answer is no unless you say yes, and `o` changes it later
(share). Summaries are always kept where you play (`telemetry.jsonl` beside
the keys, or the browser's storage); this build has no collector address, so
none leaves your machine yet. Over SSH nothing is kept or asked.

Daily on the title screen plays the day's dungeon, the same for everyone (it
changes at 00:00 UTC, 07:00 in Vietnam); your first try each day counts, and
later ones that day are practice. Every run has a seed code (`KQ3M-7XTA`) on the status line (a daily shows its date
there, and its code on the end screen and in the history); `s` in the role
picker or `--seed CODE` plays that dungeon again. Each finished run is saved
as a replay in `replays/` beside the keys; `--replay FILE` watches one, and `r`
on the death or win screen watches the run that just ended (space pauses, `.`
steps, `+` and `-` change the speed, `q` leaves). `h` on the title screen lists
your last 200 runs (`history.jsonl` beside the keys, or the browser's storage)
to watch one or play its seed again. The SSH server keeps each player's runs
by their SSH key when started with `--data DIR`, and a daily board there: pick
a name the first time, and your first daily each day is ranked once the server
has replayed it (`b` on the title shows the board and plays its runs). `c` opens the codex: a page
for each bug and item, opened the first time you see one.

Winning a run opens a harder severity: SEV3 adds a quarter more bugs, SEV2
heals nothing between depths (reaching the Root Cause still heals you whole)
and sends out-of-depth bugs twice as often, SEV1
makes the Root Cause take four fixes and bring an extra symptom each time.
Left and right in the role picker choose the level; the daily is always SEV4.

Move with `hjkl` (`yubn` diagonals), the arrow keys or the number row; `.`
waits, `>` takes the stairs (or walks to stairs you have seen), `x` explores
on its own until something needs you, `g` picks up, `i` uses an item, `t`
throws one, `d` drops one, `r` reaps a defunct Zombie Process next to you,
`;` looks around with a cursor, `z` shows the whole floor (and back to the
close-up), `?` lists every key and lets you change them, `o` sets motion,
speed, colors and the look (pixels, letters or plain), `q` quits; any key stops a walk. The mouse
works too: point at a tile to read what is there, click to walk to it. Walk into a bug to hit it. A run goes down
eight layers of the stack, one depth each: Frontend, API Gateway, Services,
Message Queue, Database, Kernel, Legacy and the Root Cause. Each layer has its
own map shape, and some rooms are vaults with loot behind a single door.
The Message Queue's lanes are conveyors (`»` `«`) that carry whoever stands
on them a tile each turn; cross where the shafts come in. Kernel space (`%`)
hurts anything that isn't root, so run sudo first or lure bugs into it.
The API Gateway's doors (`/`) are rate limited: after three turns of traffic
they shut (`+`) for five once the doorway is clear. On Services a few doors
time out 150 turns after you arrive (the sidebar counts down); they are
never the only way on. Some Database rooms are transactions: step inside
with bugs there and the doors lock until every one of them is gone. Now
and then a bug from deeper down turns up early: the log warns when you
arrive, and it is underlined on the map. Deeper down some bugs are
stranger: a Daemon stays unseen until it is next to you, Spaghetti Code
leaves tangles (`§`) that take two turns to cross, and Legacy Code can't be
killed at all, so walk round it.
A run starts by picking a role: Frontend, Backend, SRE or Data. Each starts
with its own kit and has one skill, used with `s`, that comes back 30 turns
later (Hot Reload swaps you with a bug in sight, Retry lands your next blow
twice, Rollback takes you back three turns, Query shows every bug for a
turn).
Tools (`(`) and things to wear (`[`) go on when you use them: a mechanical
keyboard hits harder, a hoodie softens blows, headphones hush your steps.
Single-use items help out of a corner: a breakpoint freezes the bugs in
sight, kill -9 ends one next to you, a firewall (`≡`) blocks a gap for ten
turns, and a refactor is the only thing that removes Legacy Code.
Each new depth gives back 3 HP (nothing at SEV2 and SEV1). Depth 8 has no stairs, only the Root Cause
(`Ω`), and you arrive there at full HP.
Nothing hurts it while its symptoms live: it marks two tiles (`◊`), calls up
a bug from the layers above on each, and hits you if you stand next to it.
Clear them and it is exposed for six turns; a hit then fixes it a step, and
three fixes win the run. Each round's symptoms come from deeper layers.
Every bug shows its next move on the map (`+` step,
`!` hit, `*` blink, `~` leak) and, on screens 70 columns or wider, in a
sidebar. Some rooms have legacy floor (`:`), which burns: production fire
(`^`) spreads across it and hurts whatever stands in it, a data flood (`≈`) is
slow to wade and puts fire out, and thick fog (`░`) blocks sight. Some bugs
start asleep (`z`): footsteps, fights and thrown items make noise that wakes
them, and a NullPointer that hears something it can't see hunts it. When you die,
the death screen is the stack trace of how it happened; any key starts a new
run.

Headless runs, for testing and balancing:

```sh
cargo run --release -p root-cause-sim -- --runs 100 -v
cargo run --release -p root-cause-sim -- --report ~/.config/root-cause/history.jsonl
```

`--report` plays nothing: it reads players' `history.jsonl` and
`telemetry.jsonl` files and prints the bot's report for them (win rate,
deaths by depth, turns per win, top killers), one block per level and role,
so real runs and the bot's sit side by side. A run in both kinds of file
counts once.

Over SSH, with nothing installed on the player's side:

```sh
cargo run -p root-cause-ssh            # listens on 127.0.0.1:2222
ssh -p 2222 127.0.0.1                  # in another terminal
```

In a browser (needs the `wasm32-unknown-unknown` target and
`wasm-bindgen-cli`; the script says which version):

```sh
scripts/build-web.sh && python3 -m http.server -d dist/web 8080
```

## Stack

Rust with Ratatui and crossterm for the terminal, russh to play over SSH, and
Ratzilla for a web build. The reasoning is in
[`docs/decisions/0002-stack-rust-ratatui.md`](docs/decisions/0002-stack-rust-ratatui.md).

## For contributors and agents

Start with [`AGENTS.md`](AGENTS.md) and the map in
[`docs/README.md`](docs/README.md). Run `scripts/check.sh` before opening a
pull request.
