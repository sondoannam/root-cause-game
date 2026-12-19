---
name: audit-harness
description: Review the whole agent harness for parts that no longer pull their weight, and start removal experiments. Use it yourself, without being asked, when scripts/session-start.sh reports "audit-harness is due" (30 days since the last audit), or when the owner says the model changed.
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
4. Write the findings to `docs/harness/audits/<date>-audit.md`.
5. Pick at most one dead or unproven part and run its removal as an
   `improve-harness` experiment: the intervention is the removal, and a later
   fresh session decides Keep (removal stays) or Remove (restore the part).
   One removal at a time, so the effect is attributable.
6. Never remove a check that encodes an accepted decision in
   `docs/decisions/`, or the harness self-check itself. List those in the
   audit for the owner instead.
