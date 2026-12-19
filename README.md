# Root Cause

A turn-based roguelike for the terminal. It is 3 AM, production is down, and
you are a debug process descending the call stack to find the root cause.
Bugs are monsters, and every bug is a mechanic: a Heisenbug only moves when you
are not looking at it, a Race Condition acts twice, a Memory Leak keeps growing.

Status: pre-alpha. Phase 0 sets up the agent harness and the foundations.

## Planned stack

Rust with Ratatui and crossterm for the terminal, russh to play over SSH, and
Ratzilla for a web build. The reasoning is in
[`docs/decisions/0002-stack-rust-ratatui.md`](docs/decisions/0002-stack-rust-ratatui.md).

## For contributors and agents

Start with [`AGENTS.md`](AGENTS.md) and the map in
[`docs/README.md`](docs/README.md). Run `scripts/check.sh` before opening a
pull request.
