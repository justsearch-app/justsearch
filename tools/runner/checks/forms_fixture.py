"""Observe the resolved arguments and environment through a tiny suite."""

import json
import os
from pathlib import Path
import subprocess
import sys


def main():
    mode, destination, *args = sys.argv[1:]
    path = Path(destination)
    # Reading the exec environment avoids CPython adding LC_CTYPE at startup.
    initial = dict(os.fsdecode(item).split("=", 1) for item in
                   Path("/proc/self/environ").read_bytes().split(b"\0") if item)
    environment = {name: initial.get(name) for name in (
        "PATH", "LANG", "LC_ALL", "LC_CTYPE", "TZ", "HOME", "USER", "LOGNAME",
        "RUNNER_CHECK_NAMED", "RUNNER_CHECK_FIXED", "RUNNER_CHECK_EXTRA",
    )}
    if mode != "suite":
        with path.open("a") as log:
            log.write(json.dumps(environment) + "\n")
        print("sample tool version")
        return

    checkout, observer, *words = args
    head = subprocess.check_output(["git", "-C", checkout, "rev-parse", "HEAD"], text=True).strip()
    observation = {"words": words, "env": environment, "checkout": checkout, "head": head}
    if any(word.startswith("--measure=") for word in words):
        observation["measurement"] = os.getloadavg()[0]
    (Path(observer) / f"run-{os.getpid()}.json").write_text(json.dumps(observation))
    (path / "results.json").write_text(json.dumps({
        "rows": [{"status": "pass"}], "observation": observation,
    }))
    print(json.dumps(observation))


if __name__ == "__main__":
    main()
