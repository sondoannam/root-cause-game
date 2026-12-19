#!/usr/bin/env python3
"""Key-to-frame latency of the SSH front end (feature p0-walk-ssh).

Spawns the OpenSSH client in a pseudo-terminal against a running
`root-cause-ssh`, alternates `l` and `h` so every key changes the screen, and
times each key from the write until the frame's bytes arrive (first byte) and
until the frame is complete (no more bytes for --quiet-ms).

    cargo run -p root-cause-ssh &   # then:
    python3 scripts/ssh-latency.py --port 2222 --keys 200

Standard library only; Unix only (uses pty).
"""

from __future__ import annotations

import argparse
import fcntl
import os
import pty
import select
import statistics
import struct
import sys
import termios
import time


def read_until_quiet(fd: int, quiet: float, limit: float) -> tuple[bytes, float | None, float]:
    """Reads until no byte arrives for `quiet` seconds. Returns the bytes, the
    time of the first byte (or None) and the time of the last."""
    data = b""
    first = None
    last = time.perf_counter()
    deadline = last + limit
    while time.perf_counter() < deadline:
        ready, _, _ = select.select([fd], [], [], quiet)
        if not ready:
            if data:
                break
            continue
        chunk = os.read(fd, 65536)
        if not chunk:
            break
        now = time.perf_counter()
        first = first or now
        last = now
        data += chunk
    return data, first, last


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--host", default="127.0.0.1")
    parser.add_argument("--port", type=int, default=2222)
    parser.add_argument("--keys", type=int, default=200)
    parser.add_argument("--quiet-ms", type=float, default=15.0)
    args = parser.parse_args()

    pid, fd = pty.fork()
    if pid == 0:
        # Give the pseudo-terminal a real size, or ssh asks the server for a
        # 0x0 screen and the frames measured would be empty.
        fcntl.ioctl(sys.stdin.fileno(), termios.TIOCSWINSZ, struct.pack("HHHH", 24, 80, 0, 0))
        os.environ["TERM"] = "xterm-256color"
        os.execvp("ssh", ["ssh", "-tt", "-p", str(args.port),
                          "-o", "StrictHostKeyChecking=no", "-o", "UserKnownHostsFile=/dev/null",
                          "-o", "LogLevel=ERROR", f"player@{args.host}"])
    quiet = args.quiet_ms / 1000
    first_frame, _, _ = read_until_quiet(fd, 0.3, 10)
    if not first_frame:
        print("no first frame from the server")
        return 1
    to_first, to_done = [], []
    for i in range(args.keys):
        sent = time.perf_counter()
        os.write(fd, b"l" if i % 2 == 0 else b"h")
        data, first, last = read_until_quiet(fd, quiet, 5)
        if first is None:
            print(f"key {i}: no frame")
            return 1
        to_first.append((first - sent) * 1000)
        to_done.append((last - sent) * 1000)
    os.write(fd, b"q")
    os.waitpid(pid, 0)

    def summary(values: list[float]) -> str:
        values = sorted(values)
        p95 = values[int(len(values) * 0.95) - 1]
        return f"median {statistics.median(values):.2f} ms, p95 {p95:.2f} ms, max {values[-1]:.2f} ms"

    print(f"{args.keys} keys over ssh to {args.host}:{args.port}")
    print(f"  key to first byte of frame: {summary(to_first)}")
    print(f"  key to complete frame:      {summary(to_done)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
