"""Stop both page helpers after pixels arrive, then hard-kill their indexer."""
import os
from pathlib import Path
import select
import signal
import subprocess
import sys
import time


def children(owner):
    for task in Path(f"/proc/{owner}/task").glob("*/children"):
        try:
            for pid in task.read_text().split():
                args = Path(f"/proc/{pid}/cmdline").read_bytes().split(b"\0")
                yield int(pid), args
        except FileNotFoundError:
            continue


reading = Path(sys.argv[1])
held = {}
with subprocess.Popen(sys.argv[2:], stdout=subprocess.DEVNULL) as owner:
    try:
        until = time.monotonic() + 30
        while len(held) < 2:
            assert owner.poll() is None and time.monotonic() < until, held
            time.sleep(0.01)
            if not reading.exists():
                continue
            for pid, args in children(owner.pid):
                if args[1:3] == [b"helper", b"draw"]:
                    role = "draw"
                elif args[0] == b"/bin/sleep" and str(pid) == reading.read_text().strip():
                    role = "ocr"
                else:
                    continue
                if role not in held:
                    held[role] = os.pidfd_open(pid)
                    signal.pidfd_send_signal(held[role], signal.SIGSTOP)
        owner.kill()
        owner.wait()
        survivors = [role for role, fd in held.items() if not select.select([fd], [], [], 3)[0]]
        assert not survivors, survivors
    finally:
        if owner.poll() is None:
            owner.kill()
        for fd in held.values():
            try:
                signal.pidfd_send_signal(fd, signal.SIGKILL)
            except ProcessLookupError:
                pass
            os.close(fd)
