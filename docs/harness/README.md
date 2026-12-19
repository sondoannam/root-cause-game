# The Harness

The harness is everything that helps a fresh agent session do correct work in
this repository: instructions, maps, decisions, plans, checks, skills,
subagents and hooks. Decision 0005 records why it is built this way.

Credits: the repository-as-system-of-record model, the decision and plan
templates, and the evidence-based improvement procedure are adapted from
[hoangnb24/repository-harness](https://github.com/hoangnb24/repository-harness)
(MIT). Session continuity (feature list, progress log, start routine) follows
Anthropic's "Effective harnesses for long-running agents"; the separate
verifier and the habit of pruning follow "Harness design for long-running
application development".

## Parts

| Part | Where | Job |
| --- | --- | --- |
| Entrypoint | `AGENTS.md`, `CLAUDE.md` | The few rules every session needs. Size-capped by the self-check. |
| Map | `docs/README.md` | Where knowledge lives, so the entrypoint stays small. |
| Authority | `docs/decisions/`, `docs/product/` | What agents must not reinterpret. |
| Continuity | `docs/plans/features.json`, `docs/progress.md`, `docs/plans/active/` | Pick up exactly where the last session stopped. |
| Path rules | `.claude/rules/` | Load only when matching files are touched. |
| Judges | `.claude/agents/verifier.md`, `.claude/agents/design-reviewer.md` | A second opinion that is not the author. |
| Skills | `.claude/skills/` | Repeatable procedures, most of them explicit-only. |
| Hooks | `.claude/settings.json` | Things that must happen every time, not when remembered. |
| Self-check | `scripts/harness-check.py` | The harness cannot rot silently. |

## The improvement loop

The harness improves only from evidence, one change at a time.

1. **Capture (every session, cheap).** When something costs an agent time,
   it appends one entry to `friction-log.md` with the `log-friction` skill:
   what happened, the evidence, and a guess at the gap.
2. **Select (agent-triggered).** `scripts/session-start.sh` says
   `improve-harness is due` when an open entry repeated ("Seen again") or let
   unfinished work be claimed done. The agent then runs `improve-harness`
   before its feature work, in a separate pull request. Nobody has to ask.
3. **Intervene (one change).** It writes a record from
   `docs/templates/harness-improvement.md` in `improvements/active/` and makes
   the smallest change at the earliest owner. Preference order:
   1. a mechanical check (test, lint, script) via `encode-invariant`;
   2. a clearer route to knowledge that already exists;
   3. a fact in the document that owns it;
   4. last, a new line in `AGENTS.md`.
4. **Verify (fresh rerun).** The next session, which did not make the change,
   sees the pending experiment at start, does the rerun task alongside its own
   work, and records whether the change was used and helped. Until then the
   record says "Pending fresh rerun" and nobody claims improvement.
5. **Keep, revise, or remove**, with the evidence recorded.
6. **Prune (every 30 days, and when the model changes).** session-start says
   `audit-harness is due` 30 days after the last audit. The audit treats each
   part as an assumption about what the model cannot do alone, classifies
   each by the evidence it still earns its place, writes
   `docs/harness/audits/<date>-audit.md`, and runs at most one removal as an
   `improve-harness` experiment, so a later session confirms the removal did
   not hurt. Checks that encode accepted decisions are never removed by an
   agent.

Friction entries carry a `Handled by:` state: empty while open, then
`<record id> (pending rerun)` during an experiment, then `<record id> (kept)`,
`(revised)` or `(removed)`. The record id is the file name without `.md`, so
it stays valid when the record moves from `active/` to `completed/`. An entry
whose experiment was removed counts as open again.

## Budgets the self-check enforces

- `AGENTS.md`: at most 80 lines. `CLAUDE.md`: at most 40 lines.
- Every skill and subagent has `name` and `description` frontmatter.
- Every relative link in `docs/` and the entrypoints resolves.
- `features.json` matches its schema; `passes` is a boolean.
- Every active improvement record names a decision state.
