#!/usr/bin/env python3
"""Report the state of the harness improvement loop at session start.

Prints friction counts and tells the agent when `improve-harness` or
`audit-harness` is due (docs/harness/README.md). Read-only. Exits 1 with a
short message, never a traceback, when it cannot read what it needs.
"""

from __future__ import annotations

import datetime as dt
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
FRICTION = ROOT / "docs/harness/friction-log.md"
ACTIVE = ROOT / "docs/harness/improvements/active"
AUDITS = ROOT / "docs/harness/audits"
AUDIT_EVERY_DAYS = 30


def friction_entries(text: str) -> list[str]:
    text = re.sub(r"<!--.*?-->", "", text, flags=re.DOTALL)
    return [chunk for chunk in re.split(r"^### ", text, flags=re.MULTILINE)[1:]]


def handled_state(entry: str) -> str:
    match = re.search(r"^- Handled by:[ \t]*(.*)$", entry, re.MULTILINE)
    value = match.group(1).strip() if match else ""
    if not value or value.endswith("(removed)"):
        return "open"
    if value.endswith("(pending rerun)"):
        return "pending"
    return "handled"


def pending_reruns() -> list[str]:
    names = []
    for record in sorted(ACTIVE.glob("*.md")):
        if record.name == "README.md":
            continue
        text = re.sub(r"<!--.*?-->", "", record.read_text(encoding="utf-8"), flags=re.DOTALL)
        if re.search(r"^## Status\s*\n+\s*Awaiting fresh rerun", text, re.MULTILINE):
            names.append(record.stem)
    return names


def last_audit_date() -> dt.date | None:
    dates = []
    for audit in AUDITS.glob("*-audit.md"):
        match = re.match(r"(\d{4}-\d{2}-\d{2})", audit.name)
        if match:
            dates.append(dt.date.fromisoformat(match.group(1)))
    if dates:
        return max(dates)
    try:
        first = subprocess.run(
            ["git", "log", "--reverse", "--format=%cs"],
            cwd=ROOT, capture_output=True, text=True, check=True,
        ).stdout.split()
        return dt.date.fromisoformat(first[0]) if first else None
    except (OSError, subprocess.CalledProcessError, ValueError):
        return None


def main() -> int:
    try:
        entries = friction_entries(FRICTION.read_text(encoding="utf-8")) if FRICTION.exists() else []
    except OSError as exc:
        print(f"Could not read the friction log ({exc}).")
        return 1

    open_entries = [e for e in entries if handled_state(e) == "open"]
    pending = sum(1 for e in entries if handled_state(e) == "pending")
    print(f"Friction entries: {len(open_entries)} open, {pending} pending a fresh rerun.")

    due = [
        e.splitlines()[0]
        for e in open_entries
        if re.search(r"^\s*-? *Seen again", e, re.MULTILINE | re.IGNORECASE)
        or re.search(r"claimed done", e, re.IGNORECASE)
    ]
    if due:
        print(f"improve-harness is due: {len(due)} qualifying entr{'y' if len(due) == 1 else 'ies'}, "
              f"first: {due[0]}")

    for name in pending_reruns():
        print(f"Experiment pending a fresh rerun: {name} (you are the fresh session; see improve-harness step 5)")

    last = last_audit_date()
    if last and (dt.date.today() - last).days >= AUDIT_EVERY_DAYS:
        print(f"audit-harness is due: last audit or start {last.isoformat()}.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
