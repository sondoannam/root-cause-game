# 0006 One Shared UI Crate For Every Front End

Date: 2026-12-19

## Status

Accepted (agent, 2026-12-19, under the owner's go-ahead to continue phase 0
alone; the owner may supersede it)

## Context

Decision 0002 lists the crates `core`, `tui`, `ssh`, `web`, `sim` and says the
web build reuses the terminal interface. Three front ends draw the same screen
with different backends: crossterm on stdout, crossterm on an SSH channel, and
Ratzilla in a browser. Putting the screen in `tui` would drag crossterm and the
terminal event loop into the web build.

## Decision

Add a sixth crate, `ui` (`root-cause-ui`), between `core` and the front ends:

- It holds every widget, the palette (with truecolor, 256 and 16-color
  fallbacks) and the keymap from a front-end-neutral `Key` to a `Command`.
- It depends on `ratatui` without the `crossterm` feature, and on nothing that
  touches a real terminal, socket or browser.
- `tui`, `ssh` and `web` keep only their event loop, backend and the
  translation of raw input into `Key`.

Ratzilla 0.3.1 uses Ratatui 0.30, the same version as the other front ends.

## Alternatives Considered

1. Widgets in `tui`, with a feature flag for the web: every front end would
   carry `tui`'s binary concerns, and feature flags multiply CI cases.
2. Each front end draws its own screen: three copies of every widget.

## Consequences

Positive:

- The screen and the keymap are written and tested once (snapshot tests run
  against `TestBackend` in `ui`).

Tradeoffs:

- One more crate to keep in the workspace.

## Follow-Up

- Mouse input, when it arrives in phase 3, goes through the same `Key`/`Command`
  layer.
