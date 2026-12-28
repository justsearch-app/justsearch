"""The steps of trial.py inside the clean Ubuntu machine, as its ordinary user. Every check is a promise of the
package; the first broken one ends the trial."""
import json
import os
import shutil
import signal
import subprocess
import sys
import time
from pathlib import Path

ROOT, HOME = Path(__file__).resolve().parent, Path.home()
SEEN, DOCS = HOME / "seen", HOME / "Schule üben"
APP = Path("/usr/lib/justsearch-desktop")
PLACES = [HOME / f"{p}/justsearch-desktop" for p in (".config", ".local/share", ".local/state")]
UNITS = HOME / ".config/systemd/user"
PROGRAMS = ["letter", "jsr", "jsr-run", "jsr-ocr", "jsr-embed"]
os.environ["XDG_RUNTIME_DIR"] = f"/run/user/{os.getuid()}"
os.environ["DBUS_SESSION_BUS_ADDRESS"] = f"unix:path=/run/user/{os.getuid()}/bus"
began, held, notes = time.monotonic(), [], {}


def check(holds, promise):
    if not holds:
        raise AssertionError(f"broken: {promise}")
    held.append(promise)
    print(f"{time.monotonic() - began:6.0f} s  {promise}", flush=True)


def run(*cmd, ok=True, **more):
    done = subprocess.run([str(c) for c in cmd], capture_output=True, text=True, **more)
    if ok and done.returncode:
        raise RuntimeError(f"{' '.join(map(str, cmd))} ended with {done.returncode}: {(done.stderr or done.stdout)[-900:]}")
    return done


def apt(*args, ok=True):
    return run("sudo", "DEBIAN_FRONTEND=noninteractive", "apt-get", "-y", "-q", "-o", "Dpkg::Use-Pty=0", *args, ok=ok)


def jsr(*args, ok=True):
    return run("jsr", *args, ok=ok).stdout


def state():
    return json.loads(jsr("state", "--json"))


def hits(words, how="--words"):
    return [Path(h["path"]).name for h in json.loads(jsr("search", "mine", words, how, "--all", "--json"))["hits"]]


def working():
    """Our programs that run now: (process, program path)."""
    found = []
    for exe in Path("/proc").glob("[0-9]*/exe"):
        try:
            at = os.readlink(exe)
        except OSError:
            continue
        if at.startswith(str(APP)):
            found.append((int(exe.parent.name), at))
    return found


def allowed():
    """Whether the system holds the one permission of packaging/linux/apparmor."""
    return "justsearch-desktop " in run("sudo", "cat", "/sys/kernel/security/apparmor/profiles").stdout


def until(what, seconds=30):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if found := what():
            return found
        time.sleep(0.2)
    return None


def settled():
    """No run works, so that the next step starts from rest."""
    until(lambda: not [p for p, at in working() if "letter" not in at], 120)


def data():
    """What a person keeps, without what a run or the window may change by itself."""
    return {str(p): p.read_bytes() for p in (PLACES[0] / "settings.json", *sorted(UNITS.glob("justsearch*"))) if p.is_file()}


# ------------------------------------------------------------------ the window, through its accessible names
def controls():
    script = ("import gi; gi.require_version('Atspi', '2.0'); from gi.repository import Atspi\n"
              "q = [(Atspi.get_desktop(0), 0)]; n = 0\n"
              "while q and n < 4000:\n o, d = q.pop(0); n += 1\n"
              " try:\n  name = o.get_name() or ''; text = ''\n"
              "  t = o.get_text_iface(); text = Atspi.Text.get_text(t, 0, -1) if t else ''\n"
              "  print(repr((name, text)))\n  q += [(o.get_child_at_index(i), d + 1) for i in range(min(o.get_child_count(), 200))]\n"
              " except Exception: pass\n")
    return run("python3", "-c", script, ok=False).stdout


def press(name):
    script = ("import gi, sys; gi.require_version('Atspi', '2.0'); from gi.repository import Atspi\n"
              "q = [Atspi.get_desktop(0)]\n"
              "while q:\n o = q.pop(0)\n"
              " try:\n  a = o.get_action_iface()\n"
              "  if o.get_name() == sys.argv[1] and a: sys.exit(0 if a.do_action(0) else 4)\n"
              "  q += [o.get_child_at_index(i) for i in range(min(o.get_child_count(), 200))]\n"
              " except Exception: pass\nsys.exit(3)\n")
    if not until(lambda: run("python3", "-c", script, name, ok=False).returncode == 0, 20):
        raise AssertionError(f"no control named {name!r}")


def shot(name):
    time.sleep(0.5)
    run("import", "-window", "root", SEEN / f"{name}.png")


def painted(name):
    """A page a person can see: names alone would also pass behind a white window. Says how long it took."""
    start = time.monotonic()
    colours = lambda: int(run("bash", "-c", "import -window root -crop 1000x700+140+120 png:- | identify -format %k -").stdout)
    done = until(lambda: colours() > 40, 15)
    notes[f"painted-{name}"] = round(time.monotonic() - start, 1)
    time.sleep(3)  # the opening picture has colours too; the page follows it
    done = done and until(lambda: colours() > 40, 5)
    shot(name)
    check(done, f"the window shows its page ({name})")


def open_window():
    """As the menu does it: the command of the desktop entry."""
    entry = Path("/usr/share/applications/justsearch-desktop.desktop").read_text()
    command = next(line[5:] for line in entry.splitlines() if line.startswith("Exec="))
    log = (SEEN / "window.log").open("ab")
    process = subprocess.Popen(command.split(), stdout=log, stderr=log)
    # The older package's window named its field otherwise.
    if not until(lambda: any(name in controls() for name in ("Search your files", "Search files")), 60):
        shot("no-window")
        raise AssertionError("the window did not open")
    return process


def see(text, seconds=25):
    return until(lambda: text in controls(), seconds)


def find(words, name, picture):
    """Typed as a person does it, whatever stood there before."""
    run("xdotool", "key", "ctrl+l")
    run("xdotool", "key", "ctrl+a")
    run("xdotool", "type", "--delay", "40", words)
    check(see(name), f"the window finds the file ({picture})")
    painted(picture)


# ------------------------------------------------------------------ the trial
def trial():
    older = ROOT / "older.deb"
    first = older if older.is_file() else ROOT / "new.deb"
    DOCS.mkdir()
    for path in (ROOT / "docs").iterdir():
        shutil.copy(path, DOCS)
    (DOCS / "lantern.txt").write_text("Nobody lit the lantern. The seaglass stayed dark for the whole winter.\n")
    sources = {p: p.read_bytes() for p in DOCS.iterdir()}
    homes = set(HOME.iterdir())
    notes["system"] = run("bash", "-c", ". /etc/os-release; echo $PRETTY_NAME; ldd --version | head -n 1").stdout.split("\n")
    apt("update")
    apt("install", "--no-install-recommends", first)
    missing = [line for p in [*PROGRAMS, "libonnxruntime.so.1.31.1"] for line in run("ldd", APP / p).stdout.splitlines() if "not found" in line]
    check(not missing, "apt brings every library the programs load, on a clean Ubuntu 24.04")
    check(run("sha256sum", "-c", "--quiet", "programs.txt", cwd=APP).returncode == 0, "every installed file is the one that was built")
    check(set(HOME.iterdir()) <= homes | {HOME / ".cache"}, "installing writes nothing into a home")

    jsr("folders", "add", DOCS)
    jsr("run")
    check(all(p.is_dir() for p in PLACES) and not (HOME / ".local/share/justsearch").exists(), "a typed jsr uses the installed places")
    check(hits("seaglass") == ["lantern.txt"], "a word in a text file is found")
    notes["first"] = state()["files"]

    jsr("schedule", "on", "--on-battery")
    said = json.loads(jsr("schedule", "--json"))
    check(said["on"] == "yes", "background updates can be turned on")
    check(f"ConditionPathExists={APP}/jsr\n" in (UNITS / "justsearch-desktop.service").read_text(), "its entries rest without the programs")
    run("systemctl", "--user", "start", "justsearch-desktop.service")
    settled()
    result = run("systemctl", "--user", "show", "justsearch-desktop.service", "-p", "Result", "-p", "ExecMainStatus").stdout
    check("Result=success" in result, "a background run works")

    # Update over the older version while the window is open and a run is working.
    apt("install", "--no-install-recommends", "xvfb", "xdotool", "imagemagick", "x11-utils", "at-spi2-core", "gir1.2-atspi-2.0", "python3-gi", "openbox")
    os.environ.update(DISPLAY=":7", NO_AT_BRIDGE="0")
    for command in [["Xvfb", ":7", "-screen", "0", "1280x900x24"], ["openbox"]]:
        subprocess.Popen(command, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        time.sleep(1.5)
    many = HOME / "Many"
    many.mkdir()
    for i in range(240):
        for path in (ROOT / "docs").iterdir():
            (many / f"{i}-{path.name}").write_bytes(path.read_bytes() + str(i).encode())
    kept = data()
    window = open_window()
    find("seaglass", "lantern.txt", "found")
    said = run("bash", "-c", "xprop -id $(xdotool search --name '^JustSearch$' | tail -n 1) WM_CLASS").stdout
    entry = Path("/usr/share/applications/justsearch-desktop.desktop").read_text()
    check(f'"{entry.split("StartupWMClass=")[1].split()[0]}"' in said, "the desktop can match the window to its menu entry and icon")
    if older.is_file():
        jsr("folders", "add", many)
        kept = data()
        busy = subprocess.Popen(["jsr", "run"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        check(until(lambda: len([1 for _, at in working() if at.endswith("/jsr")]) >= 2, 40), "a run is reading documents")
        time.sleep(2)
        update = apt("install", "--no-install-recommends", ROOT / "new.deb")
        notes["update"] = [line for line in update.stdout.splitlines() if "JustSearch" in line]
        notes["ended"] = [window.wait(5), busy.wait(5)]
        check(notes["ended"][1] != 0, "an update ends the open window and the working run")
        check(not [at for _, at in working() if "deleted" in at], "no old program goes on working with new ones")
        check(run("sha256sum", "-c", "--quiet", "programs.txt", cwd=APP).returncode == 0, "the updated programs are whole")
        check(data() == kept, "an update keeps the settings and the schedule")
        check(json.loads(jsr("schedule", "--json"))["on"] == "yes", "the schedule is still on")
        until(lambda: run("jsr", "run", ok=False).returncode == 0 and state()["files"]["waiting"]["reading"] == 0, 240)
        files = state()["files"]
        notes["after-update"] = files
        check(files["waiting"]["reading"] == 0 and not files["failed"], "the next runs finish, and no file counts as unreadable")
        check(hits("seaglass") == ["lantern.txt"], "the index is still there")
        # Cut off in the middle, then done again.
        cut = []
        for wait in (0.15, 0.4, 0.7, 1.0, 1.4):
            half = subprocess.Popen(["sudo", "setsid", "dpkg", "-i", str(older)], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            time.sleep(wait)
            run("sudo", "pkill", "-KILL", "-x", "dpkg", ok=False)
            half.wait()
            if not run("dpkg", "-s", "justsearch-desktop").stdout.count("Status: install ok installed"):
                cut.append(wait)
            run("sudo", "dpkg", "--configure", "-a", ok=False)
            apt("install", "--no-install-recommends", "--reinstall", "--allow-downgrades", ROOT / "new.deb")
            check(run("sha256sum", "-c", "--quiet", "programs.txt", cwd=APP).returncode == 0 and hits("seaglass") == ["lantern.txt"],
                  f"an update killed after {wait} s is finished by doing it again")
        notes["cut"] = cut
        check(cut, "at least one of them was really cut off half way")
    else:
        window.terminate()
        window.wait(10)

    if (ROOT / "models").is_dir():
        for folder in (ROOT / "models").iterdir():
            name = folder.name.rsplit("-", 1)[0]
            jsr("models", "check", name, ok=False)  # also makes the models place
            shutil.copytree(folder, PLACES[1] / "models" / folder.name, dirs_exist_ok=True)
            check(run("jsr", "models", "check", name, ok=False).returncode == 0, f"{name} works with only the files the package brought")
        jsr("folders", "remove", many, ok=False)
        until(lambda: run("jsr", "run", ok=False).returncode == 0 and not any(state()["files"]["waiting"].values()), 300)
        notes["optional"] = state()["files"]
        notes["found"] = dict(scan=hits("raccoons"), meaning=hits("lamp beside the sea", "--meaning"))
        check(notes["found"]["scan"], "a word that stands only in a scan is found")
        check("lantern.txt" in notes["found"]["meaning"], "a file is found by meaning, without its words")

        # An iPhone photo, opened by the system's own programs, each shut in. The machine lets nobody else shut a program in.
        media = [p.strip() for p in run("dpkg-query", "-W", "-f", "${Recommends}", "justsearch-desktop").stdout.split(",")]
        said = apt("install", "--no-install-recommends", *media).stdout
        notes["media"] = [line for line in said.splitlines() if "disk space" in line or line.startswith("Need to get")]
        apt("install", "--no-install-recommends", "libheif-examples", "libheif-plugin-x265", "fonts-dejavu-core")
        phone = HOME / "Phone"
        phone.mkdir()
        run("convert", "-size", "1200x400", "xc:white", "-font", "DejaVu-Sans", "-pointsize", "110", "-annotate", "+60+230", "harborlight 1987", "/tmp/photo.png")
        run("heif-enc", "/tmp/photo.png", "-o", phone / "IMG_0001.heic")
        jsr("folders", "add", phone)
        until(lambda: run("jsr", "run", ok=False).returncode == 0 and not any(state()["files"]["waiting"].values()), 120)
        check(hits("harborlight") == ["IMG_0001.heic"], "words in an iPhone photo are found")
        others = run("bwrap", "--ro-bind", "/", "/", "--unshare-net", "true", ok=False)
        notes["others"] = [others.returncode, others.stderr.strip()]
        check(others.returncode != 0, "the permission to shut programs in stays with JustSearch's own programs")

    # Removed while the window is open: programs go, what the person keeps stays, the schedule rests.
    window, kept = open_window(), data()
    find("seaglass", "lantern.txt", "new-found")
    if (ROOT / "models").is_dir():
        find("raccoons", notes["found"]["scan"][0], "new-scan")
        run("xdotool", "key", "Return")
        painted("new-page")
    apt("remove", "justsearch-desktop")
    check(window.wait(10) is not None and not working(), "removing ends the open window; no program of ours works")
    left = [str(p) for p in [APP, Path("/usr/bin/jsr"), Path("/usr/share/applications/justsearch-desktop.desktop"),
                             Path("/usr/share/icons/hicolor/48x48/apps/justsearch-desktop.png")] if p.exists()]
    check(not left, f"programs, command, menu entry and icon are gone {left or ''}")
    check(not allowed(), "the permission went with the programs")
    check(data() == kept and (PLACES[1] / "indexes.json").is_file(), "settings, index and models stay")
    run("systemctl", "--user", "start", "justsearch-desktop.service", "justsearch-desktop-light.service", ok=False)
    failed = run("systemctl", "--user", "list-units", "--failed", "--no-legend", "--plain").stdout
    check("justsearch" not in failed, "without the programs the schedule rests without an error")
    apt("purge", "justsearch-desktop")
    check(data() == kept, "purging touches no home")
    check(not Path("/etc/apparmor.d/justsearch-desktop").exists(), "purging leaves no rule behind")
    apt("install", "--no-install-recommends", ROOT / "new.deb")
    check(allowed(), "installing again brings the permission back")
    check(hits("seaglass") == ["lantern.txt"] and json.loads(jsr("schedule", "--json"))["on"] == "yes", "installing again finds index and schedule")
    run("systemctl", "--user", "start", "justsearch-desktop.service")
    settled()
    check("Result=success" in run("systemctl", "--user", "show", "justsearch-desktop.service", "-p", "Result").stdout, "and background runs work again")

    # Delete everything, from the window.
    window = open_window()
    # The programs belong to the system, so nobody's attempt to write them says that they run.
    refused = run("jsr", "data", "delete", ok=False)
    check(refused.returncode == 10 and (PLACES[1] / "indexes.json").is_file(), "deleting beside the open window is refused")
    press("Settings")
    press("Delete all JustSearch data…")
    time.sleep(1)
    shot("delete-asked")
    notes["delete-controls"] = [line for line in controls().splitlines() if "elete" in line][:12]
    press("Delete now")
    check(until(lambda: not any(p.exists() for p in PLACES), 40), "the window deletes settings, index, models and history")
    shot("deleted")
    check(not list(UNITS.glob("justsearch*")), "no timer is left")
    for pid, _ in working():
        os.kill(pid, signal.SIGTERM)
    check({p: p.read_bytes() for p in DOCS.iterdir()} == sources, "the documents are unchanged")


def main(steps):
    SEEN.mkdir(exist_ok=True)
    problem = None
    try:
        steps()
    except Exception as e:
        problem = f"{type(e).__name__}: {e}"
        print(problem, flush=True)
    (SEEN / "result.json").write_text(json.dumps(dict(passed=problem is None, problem=problem, held=held, notes=notes), indent=1, ensure_ascii=False))
    sys.exit(0 if problem is None else 1)


if __name__ == "__main__":
    main(trial)
