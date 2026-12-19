#!/usr/bin/env python3
"""Print feature progress and the next open features, by priority.

Exits 1 with a short message, never a traceback, when the feature list cannot
be read or ranked; scripts/harness-check.py explains what is wrong.
"""

import json
import sys
from pathlib import Path

PATH = Path(__file__).resolve().parent.parent / "docs/plans/features.json"


def main() -> int:
    try:
        data = json.loads(PATH.read_text(encoding="utf-8"))
        features = data["features"]
        todo = sorted((f for f in features if not f["passes"]), key=lambda f: f["priority"])
    except Exception as exc:  # report, never crash the session
        print(f"Could not rank features ({exc}). Run scripts/harness-check.py.")
        return 1
    print(f"Features: {len(features) - len(todo)} passing, {len(todo)} open.")
    for feature in todo[:3]:
        print(f"  next: {feature['id']} (phase {feature['phase']}): {feature['description']}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
