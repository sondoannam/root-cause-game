# Friction Log

Append-only, newest last. One entry per incident, written by the agent that
hit it (the `log-friction` skill uses this format). Keep each entry under ten
lines. Do not fix the harness here; that is `improve-harness`'s job.

Gap kinds: context, capability, domain-ownership, authority, proof,
environment.

<!-- Entry format:
### YYYY-MM-DD: short title
- Task: what you were doing (feature id if any)
- What happened: the concrete problem
- Evidence: command, output excerpt, file, or commit
- Cost: time lost, retries, or wrong work produced
- Gap: one of the kinds above, and your guess at the earliest owner
- Handled by: (filled in later with an improvement record, or "won't fix")
-->
