#!/usr/bin/env python3
"""A helper that speaks jsr's helper protocol and records how many run at once,
without a clock. Invoked by enginetool via --helper-cmd "python3 <this> <STATE>".
enginetool appends <kind> and the bounds as further arguments; they are ignored here.

Concurrency is read, not timed: on start each helper takes an exclusive lock, bumps a
live counter, updates a running maximum, and releases; then it blocks until the test
removes the file STATE/hold; then it decrements live and answers one full record with the
bytes it was given as the text (so the index content is deterministic and reader-free).
The largest value STATE/max ever reaches is the greatest number of helpers alive at once.
"""
import fcntl
import os
import struct
import sys
import time

STATE = sys.argv[1]
LOCK = os.path.join(STATE, "lock")
LIVE = os.path.join(STATE, "live")
MAX = os.path.join(STATE, "max")
HOLD = os.path.join(STATE, "hold")


def _read_int(path):
    try:
        with open(path) as f:
            return int(f.read() or "0")
    except FileNotFoundError:
        return 0


def _bump(delta):
    fd = os.open(LOCK, os.O_CREAT | os.O_RDWR, 0o600)
    fcntl.flock(fd, fcntl.LOCK_EX)
    try:
        n = _read_int(LIVE) + delta
        with open(LIVE, "w") as f:
            f.write(str(n))
        if delta > 0 and n > _read_int(MAX):
            with open(MAX, "w") as f:
                f.write(str(n))
        return n
    finally:
        fcntl.flock(fd, fcntl.LOCK_UN)
        os.close(fd)


def main():
    data = sys.stdin.buffer.read()
    _bump(+1)
    # Block until the test lets this batch drain. Polling is liveness only; the verdict
    # is the recorded maximum, not any elapsed time.
    while os.path.exists(HOLD):
        time.sleep(0.005)
    _bump(-1)

    def part(name, body):
        b = name.encode()
        return bytes([len(b)]) + b + struct.pack("<Q", len(body)) + body

    out = sys.stdout.buffer
    out.write(part("outcome", b"full") + part("text", data))
    out.flush()


if __name__ == "__main__":
    main()
