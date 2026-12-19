---
name: encode-invariant
description: Turn an accepted rule (a decision record, the vision, or the owner's explicit instruction) into a mechanical check with positive and negative proof. Only when the user explicitly asks, or when improve-harness calls for it.
disable-model-invocation: true
---

# Encode an invariant

Follow `docs/patterns/encoding-invariants.md` in full. In short:

1. Cite the authority and the exact rule. Stop if there is none, or if two
   different boundaries fit the words.
2. Fill in the boundary table: scope, allowed, forbidden, exceptions,
   diagnostic.
3. Put the check in the existing owner: a test, clippy configuration, or a
   step in `scripts/check.sh`. No new tools.
4. Prove it: a conforming case passes; a deliberate violation on a throwaway
   change fails with the intended message. Remove the violation.
5. Report the local result, whether CI runs it, and that blocking merges
   depends on branch protection, which only the owner can verify or change.
