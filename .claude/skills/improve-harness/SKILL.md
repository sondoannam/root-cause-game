---
name: improve-harness
description: Run one evidence-based improvement to this repository's agent harness. Use it yourself, without being asked, when scripts/session-start.sh reports "improve-harness is due" (open friction that repeated, or friction that let unfinished work be claimed done), or reports an experiment pending a fresh rerun.
---

# Improve the harness

Adapted from hoangnb24/repository-harness (MIT). Change one thing, prove it
helped, or take it back. Agents run this themselves; the owner reviews the
result like any other change.

## When to run

- **Experiment due:** session-start says `improve-harness is due`. That means
  an open friction entry has a "Seen again" line, or an entry says work was
  claimed done when it was not. Run steps 1 to 4 before your feature work.
- **Rerun due:** session-start lists an experiment `pending a fresh rerun`.
  You are the fresh session. Do step 5 as part of your normal work.
- Otherwise do not run it. One bad session is not a pattern.

## 1. Scope and state

- This authorizes one bounded harness experiment. It never authorizes changing
  product decisions in `docs/decisions/`, weakening or skipping a check, or
  touching CI permissions or repository settings.
- Harness changes go in their own branch and pull request, never mixed with
  feature work, so they can be reverted alone.
- Note the branch, revision, and any uncommitted work. Preserve it.

## 2. Pick the friction

Read `docs/harness/friction-log.md`. Open entries are those whose
`Handled by:` is empty or ends in `(removed)`. Pick the qualifying entry with
the most "Seen again" lines. If nothing qualifies, stop; do not invent a
baseline.

## 3. Find the earliest gap

Trace the failure to the first owner that could have prevented it: context,
capability, domain ownership, authority, proof, or environment. If the owner
is a product decision or something outside the repository, do not change the
harness: write the finding into your progress entry and raise it with the
owner instead.

## 4. State the hypothesis, then make one change

Copy `docs/templates/harness-improvement.md` to
`docs/harness/improvements/active/<date>-<slug>.md` and fill in everything up
to Intervention, including the exact task a fresh session should run as the
rerun. Then make the smallest change at that owner, in this order of
preference: a mechanical check (use the `encode-invariant` skill), a clearer
route to existing knowledge, a fact in the owning document, and only last a
new line in `AGENTS.md` (mind its size budget).

Run `scripts/check.sh`. Set each friction entry's `Handled by:` to the record
id (the file name without `.md`) followed by `(pending rerun)`. Set the
record's Status to `Awaiting fresh rerun`. Open the pull request.

## 5. Fresh rerun (a later session)

Never judge your own experiment in the session that made it; your context
already knows the answer. The next session that sees the pending rerun does
the rerun task while doing its own work, then records whether the
intervention was found, used, and changed the outcome, and decides:

- **Keep** if it was used and helped.
- **Revise** if the owner was right but the change was hard to find or use.
- **Remove** if it was not used, did not help, or added noise. Revert it.

Replace the record's Decision line, change the friction entries'
`(pending rerun)` to `(kept)`, `(revised)` or `(removed)`, move the record to
`completed/`, and note it in `docs/progress.md`. A removed intervention
reopens its friction.

## Report

In the pull request and the progress entry: representative job and
baseline, earliest gap and owner, the change and the files, check results,
rerun status.
