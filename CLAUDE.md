# Project Rules

Claude Code does not load `AGENTS.md` by itself, so import the one canonical
instruction file. Keep the bare `@` line below outside backticks.

@AGENTS.md

## Claude Code specifics

- Path-scoped rules live in `.claude/rules/` and load when you touch matching
  files. Read them; they encode accepted decisions.
- Skills in `.claude/skills/`:
  - `log-friction`: use whenever something cost you time (see AGENTS.md).
  - `improve-harness`, `audit-harness`, `encode-invariant`: run only when the
    user explicitly asks for them.
- Subagents in `.claude/agents/`:
  - `verifier`: before you set `passes: true` on a feature, ask it to check
    your claim against the verify steps. It is meant to be skeptical.
  - `design-reviewer`: for changes that touch gameplay, balance, UI, or
    content, ask it to review against the design pillars.
- Hooks in `.claude/settings.json` run the session-start orientation and
  format Rust files after you edit them.
