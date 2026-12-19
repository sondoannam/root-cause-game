# 0003 No Permanent Power Between Runs

Date: 2026-12-19

## Status

Accepted (owner, 2026-12-19)

## Context

Roguelites often carry permanent upgrades between runs (Hades-style). That
lowers the skill ceiling's meaning and makes balancing depend on save state.

## Decision

Between runs, only variety and knowledge unlock: new starting roles, challenge
levels (SEV4 to SEV1), codex entries, run history. A run's power comes only
from what is found during that run.

## Alternatives Considered

1. Permanent stat upgrades: smoother early curve, but deaths stop teaching and
   daily seeds stop being comparable.

## Consequences

Positive:

- Every run is comparable; a daily seed is a fair contest.
- Balance does not depend on how long someone has played.

Tradeoffs:

- New players may churn earlier. The onboarding depth and fast restart are the
  counterweight.
