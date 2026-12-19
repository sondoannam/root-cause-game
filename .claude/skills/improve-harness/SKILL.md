---
name: improve-harness
description: Run one evidence-based improvement to this repository's agent harness, driven by docs/harness/friction-log.md. Only when the user explicitly asks to improve the harness.
disable-model-invocation: true
---

# Improve the harness

Adapted from hoangnb24/repository-harness (MIT). Change one thing, prove it
helped, or take it back.

## 1. Authority and state

- The user's request authorizes one bounded harness experiment. It does not
  authorize changing product decisions, weakening checks, or touching CI or
  repository settings.
- Record the branch, revision, and any unrelated uncommitted work. Preserve it.

## 2. Pick the friction

Read `docs/harness/friction-log.md`. Open entries are those whose
`Handled by:` is empty or ends in `(removed)`. Choose open entries that either
repeat (same gap twice or more) or led to work being
claimed done when it was not. If nothing qualifies, report that and stop;
do not invent a baseline.

## 3. Find the earliest gap

Trace the failure to the first owner that could have prevented it: context,
capability, domain ownership, authority, proof, or environment. Name the
owner: a document, a check, a script, a decision only the owner can make, or
something outside the repository.

## 4. State the hypothesis, then make one change

Copy `docs/templates/harness-improvement.md` to
`docs/harness/improvements/active/<date>-<slug>.md` and fill in everything up
to Intervention. Then make the smallest change at that owner, in this order of
preference: a mechanical check (use the `encode-invariant` procedure), a
clearer route to existing knowledge, a fact in the owning document, and only
last a new line in `AGENTS.md` (mind its size budget).

Run `scripts/check.sh`. Set each friction entry's `Handled by:` to the record
id (the file name without `.md`) followed by `(pending rerun)`.

## 5. Fresh rerun

You cannot rerun in your own session; your context already knows the answer.
Set the record to `Awaiting fresh rerun` and write the exact task a fresh
session should run to test it. If the user arranges that rerun, record whether
the intervention was found, used, and changed the outcome, then decide Keep,
Revise, or Remove: replace the record's Decision line, change the friction
entries' `(pending rerun)` to `(kept)`, `(revised)` or `(removed)`, and move
the record to `completed/`. A removed intervention reopens its friction.

## Report

Representative job and baseline; earliest gap and owner; the change and the
files; check results; rerun status; what remains for the owner.
