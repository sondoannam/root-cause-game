---
name: log-friction
description: Append one entry to docs/harness/friction-log.md when something cost you time in this repository, such as missing context, a missing or broken command, an unclear rule, a check that proved the wrong thing, or an environment problem. Use it as soon as the friction happens, not at the end.
---

# Log friction

1. Open `docs/harness/friction-log.md`.
2. Append one entry at the end, in the format shown in the file's comment:
   date, short title, task, what happened, evidence, cost, gap kind with your
   guess at the earliest owner, and `Handled by:` left empty.
3. Evidence must be concrete: a command and an excerpt of its output, a file
   path and line, or a commit. "It was confusing" is not evidence.
4. Keep it under ten lines. Do not propose or make harness changes here.
5. Carry on with your task.

If the same friction is already logged and still open (`Handled by:` empty,
or ending in `(removed)`), append a one-line "Seen again" under that entry
with the date and task. Repetition is the signal the improvement loop looks
for.

If it is marked `(pending rerun)`, `(kept)` or `(revised)`, the fix did not
hold: write a new entry, and link the earlier entry and its record in the
evidence line.
