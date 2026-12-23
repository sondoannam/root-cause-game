#!/usr/bin/env python3
"""Homebrew formula and Scoop manifest for a release (feature p6-packages).

    scripts/package-managers.py VERSION SHA256SUMS OUT_DIR

Reads the release's checksums (lines of `HASH  ARCHIVE`, as the release
workflow writes them) and writes OUT_DIR/root-cause.rb and
OUT_DIR/root-cause.json. Every archive the formula or manifest needs must be
in SHA256SUMS. Publishing either one (a tap, a bucket) is the owner's call.
"""

import json
import pathlib
import re
import sys

REPO = "https://github.com/sondoannam/root-cause-game"
DESC = "Roguelike about a production incident, played in the terminal"

# Formula block -> target, in the order brew style wants.
BREW = [
    ("on_macos", "on_arm", "aarch64-apple-darwin"),
    ("on_macos", "on_intel", "x86_64-apple-darwin"),
    ("on_linux", "on_arm", "aarch64-unknown-linux-gnu"),
    ("on_linux", "on_intel", "x86_64-unknown-linux-gnu"),
]
WINDOWS = "x86_64-pc-windows-msvc"


def archive(version, target):
    ext = "zip" if "windows" in target else "tar.gz"
    return f"root-cause-v{version}-{target}.{ext}"


def url(version, target):
    return f"{REPO}/releases/download/v{version}/{archive(version, target)}"


def read_sums(text):
    sums = {}
    for line in text.splitlines():
        if not line.strip():
            continue
        m = re.fullmatch(r"([0-9a-f]{64})\s+\*?(\S+)", line.strip())
        if not m:
            raise SystemExit(f"SHA256SUMS: not a checksum line: {line!r}")
        sums[m.group(2)] = m.group(1)
    return sums


def need(sums, version, target):
    name = archive(version, target)
    if name not in sums:
        raise SystemExit(f"SHA256SUMS has no {name}")
    return sums[name]


def formula(version, sums):
    lines = [
        "class RootCause < Formula",
        f'  desc "{DESC}"',
        f'  homepage "{REPO}"',
        '  license any_of: ["MIT", "Apache-2.0"]',
        "",
    ]
    for os_block in ("on_macos", "on_linux"):
        lines.append(f"  {os_block} do")
        blocks = [(cpu, t) for o, cpu, t in BREW if o == os_block]
        for i, (cpu, target) in enumerate(blocks):
            if i:
                lines.append("")
            lines += [
                f"    {cpu} do",
                f'      url "{url(version, target)}"',
                f'      sha256 "{need(sums, version, target)}"',
                "    end",
            ]
        lines += ["  end", ""]
    lines += [
        "  def install",
        '    bin.install "root-cause", "root-cause-ssh"',
        "  end",
        "",
        "  test do",
        '    assert_match "root-cause #{version}", shell_output("#{bin}/root-cause --version")',
        '    assert_match "root-cause-ssh #{version}", shell_output("#{bin}/root-cause-ssh --version")',
        "  end",
        "end",
        "",
    ]
    return "\n".join(lines)


def manifest(version, sums):
    folder = f"root-cause-v{version}-{WINDOWS}"
    auto = f"root-cause-v$version-{WINDOWS}"
    return {
        "version": version,
        "description": DESC,
        "homepage": REPO,
        "license": "MIT|Apache-2.0",
        "architecture": {
            "64bit": {
                "url": url(version, WINDOWS),
                "hash": need(sums, version, WINDOWS),
                "extract_dir": folder,
            }
        },
        "bin": ["root-cause.exe", "root-cause-ssh.exe"],
        "checkver": "github",
        "autoupdate": {
            "architecture": {
                "64bit": {
                    "url": f"{REPO}/releases/download/v$version/{auto}.zip",
                    "extract_dir": auto,
                }
            }
        },
    }


def main(argv):
    if len(argv) != 4:
        raise SystemExit(__doc__)
    version, sums_path, out = argv[1], pathlib.Path(argv[2]), pathlib.Path(argv[3])
    if not re.fullmatch(r"\d+\.\d+\.\d+", version):
        raise SystemExit(f"not a version: {version}")
    sums = read_sums(sums_path.read_text())
    out.mkdir(parents=True, exist_ok=True)
    (out / "root-cause.rb").write_text(formula(version, sums))
    (out / "root-cause.json").write_text(json.dumps(manifest(version, sums), indent=4) + "\n")
    print(f"wrote {out / 'root-cause.rb'} and {out / 'root-cause.json'}")


if __name__ == "__main__":
    main(sys.argv)
