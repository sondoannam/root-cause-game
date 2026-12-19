---
name: audit-harness
description: Review the whole agent harness for parts that no longer pull their weight, and propose removals. Only when the user explicitly asks, typically after a model upgrade or every few weeks.
disable-model-invocation: true
---

# Audit the harness

Every harness part encodes an assumption about what the model cannot do on its
own. Assumptions go stale, especially when the model improves. This audit
looks for weight to remove; it does not add rules.

1. List every part: each line group in `AGENTS.md` and `CLAUDE.md`, each file
   in `.claude/rules/`, `.claude/skills/`, `.claude/agents/`, each hook, each
   check in `scripts/`.
2. For each, write the assumption it encodes and the evidence it still holds:
   friction entries, improvement records, recent git history, whether the
   rule was followed or the check ever failed usefully.
3. Classify: load-bearing (evidence it prevents real failures), unproven (no
   evidence either way), or dead (never used, duplicated, or contradicted by
   current behavior).
4. Propose removing dead parts. For unproven parts, propose a removal
   experiment: one part at a time, with the representative task a fresh
   session should run with the part removed.
5. Never remove a check that encodes an accepted decision; propose it to the
   owner instead.

Write the findings to `docs/harness/improvements/active/<date>-audit.md` and
make no other change unless the user approves the removals.
