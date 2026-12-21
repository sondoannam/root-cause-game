#!/usr/bin/env python3
"""Self-check for the agent harness (decision 0005).

Fails with an actionable message when the harness drifts: an entrypoint grows
past its budget, a skill or subagent loses its metadata, a link breaks, the
feature list loses its shape, or an improvement record has no decision state.
Standard library only, so it runs anywhere Python 3.9+ runs.
"""

from __future__ import annotations

import json
import math
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

BUDGETS = {"AGENTS.md": 80, "CLAUDE.md": 40}
FEATURE_KEYS = {"id", "phase", "priority", "description", "verify", "passes"}
DECISION_STATES = ("Keep", "Revise", "Remove", "Pending fresh rerun")
LINK_RE = re.compile(r"\[[^\]]*\]\(([^)\s]+)\)")
REF_DEF_RE = re.compile(r"^\s{0,3}\[[^\]]+\]:\s*<?([^\s>]+)>?", re.MULTILINE)
# A phase is a number; half phases (4.5) slot between whole ones.
FEATURE_TYPES = {"id": str, "phase": (int, float), "priority": int, "description": str, "verify": list, "passes": bool}

errors: list[str] = []


def rel(path: Path) -> str:
    return path.relative_to(ROOT).as_posix()


def fail(message: str) -> None:
    errors.append(message)


def check_budgets() -> None:
    for name, limit in BUDGETS.items():
        path = ROOT / name
        if not path.exists():
            fail(f"{name} is missing: it is the agent entrypoint (docs/harness/README.md).")
            continue
        lines = len(path.read_text(encoding="utf-8").splitlines())
        if lines > limit:
            fail(
                f"{name} has {lines} lines, over its budget of {limit} "
                "(docs/harness/README.md). Move detail into the document that owns it "
                "and link to it from docs/README.md."
            )
    claude = (ROOT / "CLAUDE.md").read_text(encoding="utf-8") if (ROOT / "CLAUDE.md").exists() else ""
    if not re.search(r"^@AGENTS\.md\s*$", claude, re.MULTILINE):
        fail("CLAUDE.md must import AGENTS.md with a bare '@AGENTS.md' line, or Claude Code will not load it.")


def unquote(value: str) -> str:
    """Decode a plain or quoted YAML scalar, enough for name and description."""
    if len(value) >= 2 and value[0] == value[-1] and value[0] in "'\"":
        inner = value[1:-1]
        return inner.replace("''", "'") if value[0] == "'" else inner.replace('\\"', '"')
    return value


def frontmatter(path: Path) -> dict[str, str] | None:
    text = path.read_text(encoding="utf-8")
    if not text.startswith("---\n"):
        return None
    end = text.find("\n---", 4)
    if end == -1:
        return None
    fields: dict[str, str] = {}
    for line in text[4:end].splitlines():
        match = re.match(r"^([A-Za-z_-]+):\s*(.*)$", line)
        if match:
            fields[match.group(1)] = unquote(match.group(2).strip())
    return fields


def check_skills_and_agents() -> None:
    for skill in sorted((ROOT / ".claude/skills").glob("*/SKILL.md")):
        meta = frontmatter(skill)
        if meta is None:
            fail(f"{rel(skill)} has no YAML frontmatter; add name and description.")
            continue
        for key in ("name", "description"):
            if not meta.get(key):
                fail(f"{rel(skill)} is missing '{key}' in its frontmatter.")
        if meta.get("name") and meta["name"] != skill.parent.name:
            fail(f"{rel(skill)}: name '{meta['name']}' should match its folder '{skill.parent.name}'.")
    for agent in sorted((ROOT / ".claude/agents").glob("*.md")):
        meta = frontmatter(agent)
        if meta is None or not meta.get("name") or not meta.get("description"):
            fail(f"{rel(agent)} needs frontmatter with name and description.")


def check_settings() -> None:
    path = ROOT / ".claude/settings.json"
    if not path.exists():
        return
    try:
        settings = json.loads(path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as exc:
        fail(f".claude/settings.json is not valid JSON: {exc}")
        return
    for event, groups in settings.get("hooks", {}).items():
        for group in groups:
            for hook in group.get("hooks", []):
                for script in re.findall(r"scripts/[\w./-]+\.(?:sh|py)", hook.get("command", "")):
                    if not (ROOT / script).exists():
                        fail(f".claude/settings.json {event} hook points to {script}, which does not exist.")


def markdown_files() -> list[Path]:
    files = [ROOT / "AGENTS.md", ROOT / "CLAUDE.md", ROOT / "README.md"]
    files += sorted((ROOT / "docs").rglob("*.md"))
    files += sorted((ROOT / ".claude").rglob("*.md"))
    return [f for f in files if f.exists()]


def check_links() -> None:
    for path in markdown_files():
        text = path.read_text(encoding="utf-8")
        text = re.sub(r"```.*?```", "", text, flags=re.DOTALL)
        for target in LINK_RE.findall(text) + REF_DEF_RE.findall(text):
            if re.match(r"^[a-z]+:", target) or target.startswith("#"):
                continue
            target_path = (path.parent / target.split("#", 1)[0]).resolve()
            if not target_path.exists():
                fail(f"{rel(path)} links to '{target}', which does not exist.")


def check_features() -> None:
    path = ROOT / "docs/plans/features.json"
    if not path.exists():
        fail("docs/plans/features.json is missing (docs/plans/README.md).")
        return
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as exc:
        fail(f"docs/plans/features.json is not valid JSON: {exc}")
        return
    features = data.get("features")
    if not isinstance(features, list) or not features:
        fail("docs/plans/features.json must have a non-empty 'features' list.")
        return
    seen: set[str] = set()
    for index, feature in enumerate(features):
        if not isinstance(feature, dict):
            fail(f"feature #{index} must be an object.")
            continue
        raw_id = feature.get("id")
        label = raw_id if isinstance(raw_id, str) else f"#{index}"
        missing = FEATURE_KEYS - feature.keys()
        if missing:
            fail(f"feature {label} is missing {sorted(missing)}.")
        for key, expected in FEATURE_TYPES.items():
            value = feature.get(key)
            # bool is a subclass of int in Python; reject it where an int is expected
            numeric = expected is int or expected == (int, float)
            wrong = not isinstance(value, expected) or (numeric and isinstance(value, bool))
            # json.loads takes NaN and Infinity; a phase must be a real number.
            wrong = wrong or (isinstance(value, float) and not math.isfinite(value))
            if key in feature and wrong:
                name = "number" if isinstance(expected, tuple) else expected.__name__
                fail(f"feature {label}: '{key}' must be of type {name}.")
        verify = feature.get("verify")
        if isinstance(verify, list) and (not verify or not all(isinstance(s, str) and s for s in verify)):
            fail(f"feature {label}: 'verify' must be a non-empty list of non-empty strings.")
        if isinstance(raw_id, str):
            if raw_id in seen:
                fail(f"feature id {raw_id} appears twice.")
            seen.add(raw_id)


def check_improvement_records() -> None:
    for record in sorted((ROOT / "docs/harness/improvements").rglob("*.md")):
        if record.name == "README.md":
            continue
        text = record.read_text(encoding="utf-8")
        section = re.search(r"^## Decision\s*\n(.*?)(?=^## |\Z)", text, re.MULTILINE | re.DOTALL)
        body = re.sub(r"<!--.*?-->", "", section.group(1), flags=re.DOTALL) if section else ""
        named = [state for state in DECISION_STATES if re.search(rf"\b{state}\b", body)]
        if len(named) != 1:
            fail(
                f"{rel(record)}: its Decision section must name exactly one of "
                f"{', '.join(DECISION_STATES)} (docs/templates/harness-improvement.md)."
            )


def main() -> int:
    check_budgets()
    check_skills_and_agents()
    check_settings()
    check_links()
    check_features()
    check_improvement_records()
    if errors:
        print("Harness check failed:", file=sys.stderr)
        for message in errors:
            print(f"  - {message}", file=sys.stderr)
        return 1
    print("Harness check passed.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
