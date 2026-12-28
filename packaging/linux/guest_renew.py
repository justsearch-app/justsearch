"""trial.py --renew, inside the clean Ubuntu machine: the installed older version updates itself to the newer one
through its own window, from a server on this machine. The password question is answered by a rule of polkit, for
which nobody has to type; that rule is the one thing here that no person has."""
import json
import os
import signal
import struct
import subprocess
import time
from pathlib import Path

import guest
from guest import APP, HOME, PLACES, ROOT, apt, check, controls, jsr, notes, open_window, press, run, see, shot, until, working

RELEASE = ROOT / "release"
HELPER = "/usr/libexec/justsearch-renew"
RULE = "/etc/polkit-1/rules.d/00-trial.rules"
RECORD = PLACES[0] / "updates.json"


def password(given):
    text = f"""polkit.addRule(function(action, subject) {{
  if (action.id == "app.justsearch.renew") return polkit.Result.{'YES' if given else 'NO'};
}});"""
    subprocess.run(["sudo", "tee", RULE], input=text, text=True, check=True, stdout=subprocess.DEVNULL)
    run("sudo", "systemctl", "restart", "polkit")
    time.sleep(1)


def version():
    return run("dpkg-query", "-W", "-f=${Version} ${db:Status-Status}", "justsearch-desktop", ok=False).stdout


def windows():
    return [pid for pid, at in working() if at == f"{APP}/letter"]


def waiting():
    """The copy of jsr that updates after the window; it runs from the person's own folder."""
    return run("pgrep", "-f", "update-work/jsr", ok=False).stdout.split()


def close():
    # As by a person: the window manager's own key, which asks the window to close.
    front = "xdotool search --onlyvisible --name '^JustSearch$' | tail -n 1 | xargs xdotool windowactivate --sync"
    check(see("Search your files", 60) and until(lambda: run("bash", "-c", front, ok=False).returncode == 0, 20), "the window is there")
    run("xdotool", "key", "alt+F4")
    check(until(lambda: not windows(), 15), "the window closes")
    check(until(lambda: not waiting(), 90) is not None or not waiting(), "nothing of the update goes on for long")


def look_again():
    told = json.loads(RECORD.read_text())
    for name in ["looked", "asked", "ended"]:
        told.pop(name, None)
    RECORD.write_text(json.dumps(told))


def ready():
    return see("JustSearch 0.9.9 is ready.", 60)


def damage():
    with next((PLACES[2] / "update").glob("package-*")).open("r+b") as file:
        file.seek(1000)
        file.write(b"damaged")


def back():
    """The older version once more, with the newer one waiting."""
    apt("install", "--allow-downgrades", "--no-install-recommends", ROOT / "new.deb")
    look_again()


def as_root(told, signature, package):
    sent = b"".join(struct.pack("<Q", len(part)) + part for part in [told, signature, package])
    return subprocess.run(["sudo", HELPER, "install"], input=sent, capture_output=True).returncode


def steps():
    docs = HOME / "Papers"
    docs.mkdir()
    (docs / "lantern.txt").write_text("The seaglass stayed dark for the whole winter.\n")
    apt("update")
    apt("install", "--no-install-recommends", ROOT / "new.deb")
    apt("install", "--no-install-recommends", "xvfb", "xdotool", "imagemagick", "x11-utils", "at-spi2-core", "gir1.2-atspi-2.0", "python3-gi", "openbox")
    check(version() == "0.9.8 installed", "the older version is installed")
    os.environ.update(DISPLAY=":7", NO_AT_BRIDGE="0", JUSTSEARCH_UPDATES_ADDRESS="http://127.0.0.1:8765/version.json")
    for command in [["Xvfb", ":7", "-screen", "0", "1280x900x24"], ["openbox"],
                    ["python3", "-m", "http.server", "8765", "--bind", "127.0.0.1", "--directory", str(RELEASE)]]:
        subprocess.Popen(command, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        time.sleep(1.5)
    jsr("folders", "add", docs)
    jsr("run")
    kept = guest.data()

    password(False)
    open_window()
    check(see("Keep JustSearch up to date?"), "it asks once whether to stay up to date")
    shot("asked")
    check(not (PLACES[2] / "update").exists(), "nothing is fetched before the answer")
    press("Yes")
    check(ready(), "the newer version is fetched by itself")
    shot("ready")
    press("Restart to update")
    check(until(lambda: "this needs your password" in controls(), 60), "without a password the window comes back and says why")
    shot("no-password")
    check(version() == "0.9.8 installed", "and the older version is whole")

    # The release is withdrawn while it waits.
    (RELEASE / "version.json").rename(RELEASE / "away")
    password(True)
    press("Restart to update")
    check(until(lambda: "GitHub gave no answer" in controls(), 60), "one that can't be asked for any more isn't installed")
    (RELEASE / "away").rename(RELEASE / "version.json")

    # Ended in any other way than by the person: no update.
    os.kill(windows()[0], signal.SIGKILL)
    time.sleep(4)
    check(version() == "0.9.8 installed" and not waiting(), "a window that is killed orders nothing")

    open_window()
    check(ready(), "it still waits after a new start")
    press("Restart to update")
    check(until(lambda: version() == "0.9.9 installed", 120), "Restart installs the newer version")
    check(until(windows, 30) and see("Search your files", 60), "and opens the window again")
    time.sleep(2)
    shot("updated")
    check("is ready" not in controls() and "Not updated" not in controls(), "with nothing left to say")
    check(guest.data() == kept and guest.hits("seaglass") == ["lantern.txt"], "settings and index are as they were")
    check(until(lambda: not (PLACES[2] / "update").exists(), 20), "the package is gone from the disk")
    check(run("sudo", "ls", "-A", "/var/lib/justsearch-renew").stdout.split() == ["lock"], "and root's copy as well")
    notes["log"] = run("sudo", "journalctl", "-u", "justsearch-renew", "--no-pager", "-o", "cat").stdout.splitlines()[-12:]

    # What root's side does with what it shouldn't get, beside the open window and without it.
    told, signature = (RELEASE / "version.json").read_bytes(), (RELEASE / "version.json.sig").read_bytes()
    package = next(RELEASE.glob("*.deb")).read_bytes()
    check(as_root(told, signature, package) == 21, "root refuses the version that is there already")
    close()
    check(version() == "0.9.9 installed" and not windows(), "a close without anything newer only closes")
    back()
    check(as_root(told, signature, package[:-1] + b"x") == 20, "root refuses other bytes of the same size")
    check(as_root(told.replace(b"0.9.9", b"9.9.9"), signature, package) == 20, "root refuses a changed list")
    check(as_root(b"", b"", b"") == 20 and version() == "0.9.8 installed", "root refuses nothing at all")
    window = open_window()
    check(as_root(told, signature, package) == 10 and window.poll() is None, "root never ends an open window")

    # Closed, not restarted: installed in silence.
    check(ready(), "the older version finds the newer one again")
    close()
    check(until(lambda: version() == "0.9.9 installed", 90), "closing the window installs it")
    time.sleep(5)
    check(not windows(), "and opens nothing")

    # Closed without a line to the outside, the next close installs it.
    back()
    open_window()
    check(ready(), "it waits")
    (RELEASE / "version.json").rename(RELEASE / "away")
    close()
    check(version() == "0.9.8 installed", "closing installs nothing while nobody answers")
    (RELEASE / "away").rename(RELEASE / "version.json")
    open_window()
    check(ready() and "Not updated" not in controls(), "that is not worth a word")
    close()
    check(until(lambda: version() == "0.9.9 installed", 90), "and the next close installs it")

    # Refused at closing, it isn't asked at the next closing.
    password(False)
    back()
    open_window()
    check(ready(), "it waits")
    close()
    first = json.loads(RECORD.read_text())
    check(first.get("asked") == "0.9.9" and first.get("ended") == "no-password", "closing asks the password once")
    open_window()
    check(see("this needs your password"), "the next window says why nothing changed")
    password(True)
    close()
    time.sleep(3)
    check(version() == "0.9.8 installed", "and closing doesn't ask again for the same version")

    # The system ends the window, as another package manager would: it closes in order, and orders nothing.
    window = open_window()
    window.terminate()
    check(until(lambda: window.poll() is not None, 10) and window.returncode == 0, "ended by the system it still closes in order")
    check(not waiting() and version() == "0.9.8 installed", "and that installs nothing")

    # Cut between the two halves of a package: the files are the new ones, the rest is missing.
    run("sudo", "dpkg", "--unpack", next(RELEASE.glob("*.deb")))
    check(version() == "0.9.9 unpacked", "an update is cut short")
    open_window()
    check(see("The last update was cut short"), "the window says so")
    shot("cut-short")
    press("Finish")
    check(until(lambda: version() == "0.9.9 installed", 60) and until(windows, 30), "Finish puts it in order and opens the window again")
    close()

    # The same while the files are being exchanged: the package system wants it once more.
    back()
    run("sudo", "sed", "-i", "/^Package: justsearch-desktop$/,/^$/s/^Status: .*/Status: install reinstreq half-installed/", "/var/lib/dpkg/status")
    check(version() == "0.9.8 half-installed", "an update is cut in the middle of the files")
    open_window()
    check(see("The last update was cut short"), "that is said there too")
    check(until(lambda: list((PLACES[2] / "update").glob("package-*")), 60), "and the newer version is fetched")
    (RELEASE / "version.json").rename(RELEASE / "away")
    press("Finish")
    check(until(lambda: version() == "0.9.9 installed", 120) and until(windows, 30), "it is installed over what was half there, also when nobody answers")
    (RELEASE / "away").rename(RELEASE / "version.json")
    close()

    # And once the window's own file is exchanged: the programs count themselves as the newer version already.
    back()
    open_window()
    check(ready(), "it waits")
    os.kill(windows()[0], signal.SIGKILL)
    cut = ROOT / "cut.py"
    cut.write_text(f"""import os, subprocess, sys
was = os.stat("{APP}/letter").st_ino
dpkg = subprocess.Popen(["dpkg", "--unpack", sys.argv[1]], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
while dpkg.poll() is None:
    try:
        if os.stat("{APP}/letter").st_ino != was:
            dpkg.kill()
            break
    except FileNotFoundError:
        pass
dpkg.wait()
""")
    run("sudo", "python3", cut, next(RELEASE.glob("*.deb")))
    notes["cut-late"] = version()
    check(version().endswith(" half-installed"), "an update is cut after the window was exchanged")
    open_window()
    check(see("The last update was cut short"), "the newer window says so")
    # Its package is damaged as well: that one goes, and the same version is loaded once more.
    damage()
    look_again()
    press("Finish")
    check(until(lambda: not list((PLACES[2] / "update").glob("package-*")), 60), "a damaged package is not used for it")
    check(until(lambda: list((PLACES[2] / "update").glob("package-*")), 60), "and is loaded again")
    check(version().endswith(" half-installed") and see("The last update was cut short", 30), "the window still says what is missing")
    press("Finish")
    check(until(lambda: version() == "0.9.9 installed", 120) and until(windows, 30), "Finish installs the package that still lies there")
    check(apt("--simulate", "install", "--reinstall", "base-files").returncode == 0, "and the system's package manager works again")
    close()

    # What waits was damaged on the disk: it goes, and is loaded again without a press.
    back()
    open_window()
    check(ready(), "it waits")
    damage()
    press("Restart to update")
    check(until(lambda: "the download was damaged" in controls(), 60) and version() == "0.9.8 installed", "a damaged package is not installed")
    check(until(lambda: list((PLACES[2] / "update").glob("package-*")), 60) and see("Restart to update", 30), "and it is loaded again by itself")
    press("Restart to update")
    check(until(lambda: version() == "0.9.9 installed", 120) and until(windows, 30), "which is then installed")
    close()

    # Killed for real, at whatever moment that hits.
    states = []
    for wait in [0.2, 0.8, 1.6, 2.6]:
        back()
        open_window()
        check(ready(), "it waits")
        press("Restart to update")
        unit = lambda: run("systemctl", "is-active", "justsearch-renew", ok=False).stdout.strip() in ("active", "activating")
        until(unit, 60)
        time.sleep(wait)
        run("sudo", "systemctl", "kill", "--signal=KILL", "justsearch-renew", ok=False)
        check(until(lambda: windows() and "Search your files" in controls(), 60), "killed, the window comes back")
        states.append(version())
        time.sleep(2)
        if version() != "0.9.9 installed":
            press("Finish" if not version().endswith(" installed") else "Restart to update")
            check(until(lambda: version() == "0.9.9 installed", 120) and until(windows, 30), f"and the next press installs it ({states[-1]})")
        close()
    notes["killed"] = states

    # A No takes everything away: the package at once, and the next close installs nothing.
    back()
    open_window()
    check(ready(), "it waits")
    press("Settings")
    time.sleep(1)
    shot("settings")
    press("Keep JustSearch up to date")
    check(until(lambda: not list((PLACES[2] / "update").glob("*")), 20), "after a No nothing is kept of it")
    run("xdotool", "key", "Escape")
    close()
    time.sleep(3)
    check(version() == "0.9.8 installed" and not waiting(), "and closing installs nothing")


def told():
    """What was there when a step failed."""
    try:
        steps()
    except Exception:
        shot("failed")
        notes["window"] = controls().splitlines()[-60:]
        notes["programs"] = run("pgrep", "-af", "justsearch|jsr|letter|pkexec", ok=False).stdout.splitlines()
        notes["record"] = RECORD.read_text() if RECORD.exists() else None
        notes["package"] = version()
        notes["files"] = [str(p) for p in PLACES[2].rglob("*")]
        notes["log"] = run("sudo", "journalctl", "-n", "60", "--no-pager", "-o", "cat").stdout.splitlines()
        raise


guest.main(told)
