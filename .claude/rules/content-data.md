---
paths:
  - "content/**"
  - "docs/product/bestiary.md"
---

# Game content

- Bugs, items, and vaults are data (RON), loaded through serde and validated
  at load time with an error that names the file and field.
- A new bug needs a mechanic that no existing bug has (vision pillar 6). Add or
  update its row in `docs/product/bestiary.md` in the same change.
- Every new bug or item must be readable in one second: a distinct glyph and
  color pair, and its telegraph must be visible without color.
- Ask the `design-reviewer` subagent to review new content before you mark the
  feature as passing.
