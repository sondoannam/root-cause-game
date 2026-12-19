# Encoding Invariants

Turn an accepted rule into a check that fails with a useful message. Adapted
from hoangnb24/repository-harness (MIT).

## 1. Find the authority

Cite the accepted source (a decision record, the vision, or the owner's
explicit instruction) and the exact rule. A convention, a repeated pattern, or
an existing test is not authority. If two different boundaries fit the words,
stop and ask.

## 2. Write the boundary down

| Field | Content |
| --- | --- |
| Authority | Source and exact rule |
| Scope | Crates, files, or data covered |
| Allowed | At least one conforming example |
| Forbidden | The precise thing to reject |
| Exceptions | Only those the authority states |
| Diagnostic | What broke, which rule, where it is written, what to do instead |

## 3. Use the existing check owner

In order of preference: a unit or property test, clippy configuration
(`disallowed-types`, `disallowed-methods`), a `cargo test` that inspects
source or data, then a step in `scripts/check.sh`. Do not add a new tool just
because it could enforce the rule.

Example diagnostic:

```text
core/src/ai.rs:42 uses std::collections::HashMap: iteration order is not
deterministic (docs/decisions/0004-determinism.md, rule 3). Use BTreeMap or
IndexMap.
```

## 4. Prove both directions

- Positive: a conforming case passes.
- Negative: a deliberate violation on a throwaway change fails with the
  intended diagnostic. Never leave the violation in the tree.

## 5. Report enforcement honestly

Report separately: the local command and its result, whether CI runs it, and
whether CI actually blocks merging (branch protection is the owner's setting).
