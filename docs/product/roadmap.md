# Roadmap

Every phase ends with something playable or demonstrable. Exit criteria are
what make a phase done; they map to entries in `docs/plans/features.json`.

| Phase | Goal | Exit criteria | Fun measure |
| --- | --- | --- | --- |
| 0. Harness and foundation | Agents can work safely; the core runs everywhere | Harness checks green in CI; Cargo workspace with `core`, `tui`, `ssh`, `web`, `sim`; `@` walks a static map locally, over `ssh localhost`, and in a browser via Ratzilla; deterministic RNG with golden test | Frame time for an 80x40 full-color redraw; key latency over SSH |
| 1. Core loop | First playable | BSP maps, symmetric shadowcasting, energy scheduler, bump combat, 3 telegraphing bugs, stairs, 5 depths, stack-trace death screen, message log | Three fresh players, no instructions: how often they restart right after dying |
| 2. Systems that talk | Emergent situations | Inventory, unidentified packages, throwing, fire/fog/flood, Dijkstra-map AI (chase, flee, desire), noise and stealth, 10 to 12 bugs | Emergent stories per playtest; pick rate per item |
| 3. Game feel | It feels good | Non-blocking animation layer, hit flash, shake, projectiles, colored light, auto-explore, travel, mouse, inspect, keybinds, accessibility options | Juice on vs off with testers; time from death to new run |
| 4. Depth and content | A complete, winnable game | 8 layers with distinct generators, Root Cause boss, 25+ bugs, 30+ items, 4 starting roles, threat budget, signposted out-of-depth | Win rate 5 to 15% for experienced players; deaths not piled on one depth; bot sims |
| 4.5. Visual craft | It looks hand-made | Joined walls in a line style per layer, textured floors, background light, a framed side panel, a title screen, crafted death and win screens, motion that carries meaning; truecolor first with 256 and 16 color fallbacks | The owner's look at the gallery; SSH bytes per move within the frame budget |
| 5. Replayability | Reasons to come back | Seeds, daily dungeon, replays, SSH server with daily leaderboard verified by replay, run history, codex, SEV4 to SEV1 difficulty | Share of players returning for the next daily |
| 6. Launch | Anyone can play with one command | Onboarding depth 0, opt-in telemetry balancing, GitHub Releases, Homebrew, Scoop, `cargo install`, web build, trailer | Players finishing depth 0 without reading anything |
| 7. Expansion | Optional | Folklore expansion, data-file mods, spectate over SSH | |

The research behind this roadmap lives in the owner's planning document
"Roguelike terminal: nghiên cứu và roadmap" (Vietnamese).
