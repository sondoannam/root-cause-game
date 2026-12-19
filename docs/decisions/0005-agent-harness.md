# 0005 Agent Harness With An Evidence-Based Improvement Loop

Date: 2026-12-19

## Status

Proposed (awaiting the owner's review of the harness pull request)

## Context

Most of the code will be written by Claude agents in sessions that start with
no memory of earlier ones. The owner reviews and approves. Agents fail for
ordinary reasons: intent that lives only in chat, unclear authority, claiming
"done" without proof, and losing context between sessions. The harness should
also get better over time instead of growing into a pile of rules.

## Decision

1. **Repository as system of record**, adapted from
   [hoangnb24/repository-harness](https://github.com/hoangnb24/repository-harness):
   a compact `AGENTS.md`, a map in `docs/README.md`, decision records, optional
   execution plans, templates.
2. **Long-running continuity**, from Anthropic's "Effective harnesses for
   long-running agents": a JSON feature list where agents only flip `passes`, a
   short progress log, a start-of-session routine, one feature at a time.
3. **Separate the judge from the builder**, from Anthropic's "Harness design
   for long-running application development": a skeptical `verifier`
   subagent checks done-claims, a `design-reviewer` subagent checks changes
   against the pillars.
4. **Self-improvement loop with evidence, run by the agents:** agents log
   friction cheaply; when session-start reports a repeated or serious
   friction, the agent runs `improve-harness`, which changes one thing per
   experiment in its own pull request, prefers mechanical checks over prose,
   and keeps the change only after a later fresh session confirms it.
   `audit-harness` runs every 30 days and removes parts that are no longer
   load-bearing, one at a time. The owner decided on 2026-12-19 that agents,
   not the owner, trigger these.
5. **The harness checks itself** (`scripts/harness-check.py`), so it cannot
   silently rot: entrypoint size budget, skill and agent metadata, working
   links, feature list schema.

## Alternatives Considered

1. Install repository-harness as is: its Rust updater and Codex-oriented skill
   layout add maintenance we do not need; we keep its principles and templates.
2. Automatic reflection after every task: tends to accumulate rules nobody
   verified. Rejected in favor of explicit, evidence-backed improvement.

## Consequences

Positive:

- Fresh sessions orient in one command and one file.
- Every harness rule has a recorded reason and a removal condition.

Tradeoffs:

- Agents spend a little time on bookkeeping each session (progress entry,
  friction log).
