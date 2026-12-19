# Plans

- `features.json`: the verifiable checklist. Each feature has an `id`,
  `phase`, `priority` (lower first), `description`, `verify` steps and
  `passes`. Agents only change `passes`, and only after exercising the verify
  steps. Adding, removing or rewording features is the owner's call.
- `active/`: execution plans for multi-session work, from
  `../templates/exec-plan.md`.
- `completed/`: finished plans, kept for their decisions and evidence.

JSON is deliberate: agents are less likely to rewrite structured entries than
prose checklists.
