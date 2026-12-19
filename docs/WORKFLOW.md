# Workflow: Authority, Scope, Evidence

## Authority

In order of precedence:

1. The owner's explicit instruction in the current conversation.
2. Accepted records in `docs/decisions/`.
3. `docs/product/` for intent, `features.json` for what "done" means.
4. Code and tests for current behavior.

Code shows what the game does, not what it should do. A default value, a
repeated pattern, or an existing test is not authority for new policy. When two
reasonable readings of an accepted rule lead to different results, stop and ask
for the smallest decision that resolves it.

## Scope

- Do what was asked. Discovery does not authorize edits, installs, or changes
  to CI or repository settings.
- Small changes stay small: no plan, no decision record, no new process unless
  the change is lasting or risky.
- Lasting choices (architecture, content format, determinism, save format,
  public commands) get a decision record from `docs/templates/decision.md`.
- Multi-session work gets an execution plan in `docs/plans/active/`.

## Evidence

- A claim of "works" names the command or play-through that showed it, and
  what it did not cover.
- Unit tests prove rules. A feature that the player sees also needs a
  scripted run through the real loop (headless sim, replay, or snapshot of the
  rendered buffer).
- A green CI badge does not prove a check ran on your change; look at the run.
- Keep unknowns explicit. "Not verified on Windows" is a fine sentence.

## Ending a session

1. `scripts/check.sh` passes, or you state exactly what fails and why.
2. Update `features.json` (only `passes`), the active plan's Progress, and add
   a `docs/progress.md` entry.
3. Log friction if anything cost you time.
4. Commit with a message that says what changed and how it was verified.
