#!/usr/bin/env python3
"""trial.py <scenario> <setup.exe> <out folder> [--older SETUP] [--docs DIR] [--models DIR] [--renew DIR] [--seconds N]

Installs the built setup on a fresh copy of the clean Windows 11 machine (tools/windows.py) as an ordinary user
without network, and uses it as a person would. trial.ps1 holds the steps. Scenarios:
  models   words, then both downloads put in place by hand: damaged, repaired, scan read, found by meaning
  window   the real window: search, a second start, cited page, setup while it is open, restart of Windows, search again
  life     background updates, assistant, update over --older while a run works, killed setups, uninstall
  leave    uninstalls held up by a terminal, an open file, a kill or a full disk
  erase    "Delete all JustSearch data": window button, working run, held file, junctions, uninstall with data
  beside   that deletion beside a person's own files, a window opened again, held settings, missing programs
  update   the installed version updates itself through its window to the one in --renew: beside an assistant, at closing,
           with a killed setup, with Windows restarted before it and in the middle of it
--renew is the folder of a release (setup, version.json, version.json.sig); both setups are trial packages of build.py.
--models holds the two model folders under the names `jsr models` gives them. Pictures and result.json go to <out>."""
import argparse
import base64
import json
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO / "tools"))
import windows as W


def lines(serial):
    if not serial.is_file():
        return []
    return [p for p in (l.split(" ") for l in serial.read_text(errors="replace").splitlines()) if p[0] in ("TRIAL", "SHOT")]


def main():
    ask = argparse.ArgumentParser(usage=__doc__)
    ask.add_argument("scenario", choices=["models", "window", "life", "leave", "erase", "beside", "update"])
    ask.add_argument("setup", type=Path)
    ask.add_argument("out", type=Path)
    ask.add_argument("--older", type=Path)
    ask.add_argument("--docs", type=Path)
    ask.add_argument("--models", type=Path)
    ask.add_argument("--renew", type=Path)
    ask.add_argument("--seconds", type=int, default=420)
    a = ask.parse_args()
    out = a.out.resolve()
    out.mkdir(parents=True, exist_ok=True)
    place, lock, machine = W.windows_dir(), W.take_lock(), None
    run = place / f"run-trial-{os.getpid()}"
    try:
        W.admit(place, 20)
        bundle = run / "bundle"
        (bundle / "docs").mkdir(parents=True)
        shutil.copy(Path(__file__).with_name("trial.ps1"), bundle / "guest.ps1")
        (bundle / "scenario.txt").write_text(a.scenario)
        shutil.copy(a.setup, bundle / "setup.exe")
        if a.older:
            shutil.copy(a.older, bundle / "older.exe")
        for path in sorted(a.docs.iterdir()) if a.docs else []:
            shutil.copy(path, bundle / "docs")
        if a.models and a.scenario == "models":
            shutil.copytree(a.models, bundle / "models")
        if a.scenario == "update":
            shutil.copytree(a.renew, bundle / "release")
        iso, disk, serial = run / "bundle.iso", run / "overlay.qcow2", run / "serial.log"
        W.subprocess.run(["genisoimage", "-quiet", "-udf", "-allow-limited-size", "-iso-level", "3", "-D", "-J", "-joliet-long", "-r",
                          "-V", "JSRBUNDLE", "-o", iso, bundle], check=True)
        subprocess.run(["qemu-img", "create", "-q", "-f", "qcow2", "-b", place / "base.qcow2", "-F", "qcow2", disk], check=True)
        began, shown = time.monotonic(), set()
        with (out / "qemu.log").open("wb") as log:
            machine = W.Machine(W.qemu_command(run, disk, [iso], serial, reboot=a.scenario in ("window", "update")), run, lock, log)
        status = None
        while time.monotonic() < began + a.seconds and status is None:
            status = machine.wait(time.monotonic() + 0.4)
            for part in lines(serial):
                if part[0] == "SHOT" and len(part) == 2 and part[1] not in shown:
                    shown.add(part[1])
                    W.screendump(run, out / f"{part[1]}.png")
        machine.stop()
        seen = {p[1]: json.loads(base64.b64decode(p[2])) for p in lines(serial) if p[0] == "TRIAL" and len(p) == 3}
        result = dict(scenario=a.scenario, setup=a.setup.name, end=str(status), seconds=round(time.monotonic() - began),
                      passed=status == 0 and "finished" in seen and "failed" not in seen, guest=seen)
        (out / "result.json").write_text(json.dumps(result, indent=1, ensure_ascii=False))
        print(json.dumps(result, indent=1, ensure_ascii=False))
        return 0 if result["passed"] else 1
    finally:
        if machine:
            machine.release()
        if run.is_dir():
            shutil.rmtree(run)
        os.close(lock)


sys.exit(main())
