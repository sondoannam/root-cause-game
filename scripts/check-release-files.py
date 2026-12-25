#!/usr/bin/env python3
"""Check that a release folder holds exactly the files a release should.

    scripts/check-release-files.py VERSION DIR

The files are: one archive per target, the web archive, SHA256SUMS listing
exactly those archives with matching sums, the Homebrew formula and the Scoop
manifest. Anything missing or extra fails, so no job can slip a file into a
draft release, and a draft never goes out with a file short.
"""

import hashlib
import re
import sys
from pathlib import Path

TARGETS = {
    "x86_64-unknown-linux-gnu": "tar.gz",
    "aarch64-unknown-linux-gnu": "tar.gz",
    "aarch64-apple-darwin": "tar.gz",
    "x86_64-apple-darwin": "tar.gz",
    "x86_64-pc-windows-msvc": "zip",
}


def main() -> int:
    if len(sys.argv) != 3:
        print(__doc__)
        return 2
    version, folder = sys.argv[1], Path(sys.argv[2])
    archives = {f"root-cause-v{version}-{t}.{ext}" for t, ext in TARGETS.items()}
    archives.add(f"root-cause-v{version}-web.zip")
    expected = archives | {"SHA256SUMS", "root-cause.rb", "root-cause.json"}
    found = {p.name for p in folder.iterdir()}
    problems = [f"missing: {n}" for n in sorted(expected - found)]
    problems += [f"not expected: {n}" for n in sorted(found - expected)]
    if not problems:
        listed = {}
        for line in (folder / "SHA256SUMS").read_text(encoding="utf-8").splitlines():
            if not line.strip():
                continue
            # The same form package-managers.py reads: Windows may mark binary mode with *.
            m = re.fullmatch(r"([0-9a-f]{64})\s+\*?(\S+)", line.strip())
            if not m:
                problems.append(f"SHA256SUMS: not a checksum line: {line!r}")
                continue
            listed[m.group(2)] = m.group(1)
        if set(listed) != archives:
            problems.append(f"SHA256SUMS lists {sorted(listed)}, expected {sorted(archives)}")
        for name in sorted(archives & set(listed)):
            actual = hashlib.sha256((folder / name).read_bytes()).hexdigest()
            if actual != listed[name]:
                problems.append(f"checksum differs: {name}")
    for p in problems:
        print(p)
    if problems:
        return 1
    print(f"{len(expected)} release files, as expected")
    return 0


if __name__ == "__main__":
    sys.exit(main())
