#!/usr/bin/env python3
"""Runs the workspace's tests inside a Windows 11 virtual machine (docs/building-and-checks.md).

Usage, from the repository root (through tools/windows.sh):
  tools/windows.sh [-p <part>]...      build the tests for Windows, run them in the machine
  tools/windows.sh build <install image>   build the base machine from a Windows 11 install image

Exit status: 0 every expected test passed; 1 a test failed or did not run; 2 the machine or the
run is broken; 3 not run (memory short, disk short, another run going).
Environment: JSR_WINDOWS_DIR, JSR_WINDOWS_TIMEOUT, JSR_WINDOWS_MIN_MEM_GB, JSR_WINDOWS_MIN_DISK_GB.
"""
import base64
import json
import os
import re
import secrets
import shutil
import signal
import socket
import subprocess
import sys
import time
from datetime import datetime, timedelta, timezone
from pathlib import Path

TARGET = "x86_64-pc-windows-gnu"
LINKER = "x86_64-w64-mingw32-gcc"
MODEL_TOOL = "jsr-test-tools/model_curl.exe"
HERE = Path(__file__).resolve().parent
GUEST = HERE / "windows"
LEFT_OUT = GUEST / "left-out.tsv"
MEM_FLOOR_GB = 10  # the shared machine's rule: never start with less MemAvailable than this
BUILD_DISK_FLOOR_GB = 150  # the shared machine's rule for building the base image
BUILD_LIMIT_S = 3 * 3600
PROGRAM_LIMIT_S = 900  # one test program inside the guest; the whole run has JSR_WINDOWS_TIMEOUT
OUTPUT_CAP = 256 * 1024  # bytes of one program's output sent back over the serial port
KEEP_LOGS = 20
WATCHDOG_EVERY_S = 5
WATCHDOG_LASTS_S = 30
WATCHDOG_MEM_GB = 4
WATCHDOG_PSI = 5.0
WATCHDOG_PAUSE = timedelta(minutes=15)


class Stop(Exception):
    def __init__(self, status, line):
        super().__init__(line)
        self.status, self.line = status, line


def env_number(name, default):
    value = os.environ.get(name, "")
    if not value:
        return default
    try:
        return float(value)
    except ValueError:
        raise Stop(2, f"broken: {name} is not a number: {value!r}") from None


def windows_dir():
    wdir = Path(os.environ.get("JSR_WINDOWS_DIR") or Path.home() / "justsearch-data/windows")
    try:
        wdir.mkdir(parents=True, exist_ok=True)
    except OSError as e:
        raise Stop(2, f"broken: the machine folder {wdir} cannot be made ({e})") from None
    return wdir


def state_dir():
    """The lock and the watchdog's stops: one place for every machine folder, so a second folder
    cannot run a second machine or step around the watchdog's pause."""
    state = Path.home() / ".local/state/jsr-windows"
    try:
        state.mkdir(parents=True, exist_ok=True)
    except OSError as e:
        raise Stop(2, f"broken: the state folder {state} cannot be made ({e})") from None
    return state


def take_lock():
    """Holds the lock for this process and the sentinel; a second run or build finds it taken."""
    import fcntl
    try:
        fd = os.open(state_dir() / "lock", os.O_RDWR | os.O_CREAT, 0o644)
    except OSError as e:
        raise Stop(2, f"broken: the lock in {state_dir()} cannot be opened ({e})") from None
    try:
        fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except BlockingIOError:
        raise Stop(3, "not run: another Windows run or build is going") from None
    return fd


def mem_available_gb():
    for line in Path("/proc/meminfo").read_text().splitlines():
        if line.startswith("MemAvailable:"):
            return int(line.split()[1]) / 2**20
    return 0.0


def pressure_full_avg10():
    for line in Path("/proc/pressure/memory").read_text().splitlines():
        if line.startswith("full "):
            return float(dict(f.split("=") for f in line.split()[1:])["avg10"])
    return 0.0


def group_room_gb():
    """Room left in the agents' memory group: its MemoryHigh minus its memory.current, with the
    inactive file cache counted as free; or None with the reason when its files cannot be read."""
    uid = os.getuid()
    group = Path(f"/sys/fs/cgroup/user.slice/user-{uid}.slice/user@{uid}.service/agents.slice")
    try:
        current = int((group / "memory.current").read_text())
        stat = dict(l.split() for l in (group / "memory.stat").read_text().splitlines())
        current -= int(stat["inactive_file"])
        limit = (group / "memory.high").read_text().strip()
        if limit == "max":
            limit = (group / "memory.max").read_text().strip()
    except (OSError, ValueError, KeyError) as e:
        return None, f"the agents' memory group cannot be read ({e}); going by MemAvailable alone"
    if limit == "max":
        return float("inf"), None
    return (int(limit) - current) / 2**30, None


def watchdog_stops():
    try:
        return [datetime.fromisoformat(l) for l in (state_dir() / "watchdog-stops").read_text().split()]
    except (OSError, ValueError):
        return []


def admit(wdir, min_disk_gb, extra_paths=()):
    """The shared machine's start condition; raises Stop(3) with the reason when it does not hold."""
    now = datetime.now(timezone.utc)
    stops = watchdog_stops()
    if stops and now - max(stops) < WATCHDOG_PAUSE:
        retry = (max(stops) + WATCHDOG_PAUSE).strftime("%H:%M UTC")
        raise Stop(3, f"not run: the watchdog stopped the machine at {max(stops):%H:%M} UTC; next try from {retry}")
    mem_gb = max(MEM_FLOOR_GB, env_number("JSR_WINDOWS_MIN_MEM_GB", MEM_FLOOR_GB))
    avail = mem_available_gb()
    if avail < mem_gb:
        raise Stop(3, f"not run: memory short ({avail:.1f} GB available, {mem_gb:g} GB needed)")
    room, why = group_room_gb()
    if why:
        print(f"windows: note: {why}", file=sys.stderr, flush=True)
    elif room < mem_gb:
        raise Stop(3, f"not run: memory short (the agents' memory group has {room:.1f} GB of room, {mem_gb:g} GB needed)")
    for path in (wdir, *extra_paths):
        free = shutil.disk_usage(path).free / 2**30
        if free < min_disk_gb:
            raise Stop(3, f"not run: disk short ({free:.0f} GB free on {path}, {min_disk_gb:g} GB needed)")


class Watchdog:
    """Samples the host every WATCHDOG_EVERY_S; names a reason once low memory or memory
    pressure has lasted WATCHDOG_LASTS_S."""

    def __init__(self):
        self.since = {}

    def sample(self):
        now = time.monotonic()
        avail, full = mem_available_gb(), pressure_full_avg10()
        for key, bad, text in (("mem", avail < WATCHDOG_MEM_GB, f"host MemAvailable {avail:.1f} GB, under {WATCHDOG_MEM_GB} GB"),
                               ("psi", full > WATCHDOG_PSI, f"memory pressure full avg10 {full:.2f}, above {WATCHDOG_PSI}")):
            if not bad:
                self.since.pop(key, None)
                continue
            first = self.since.setdefault(key, now)
            if now - first >= WATCHDOG_LASTS_S:
                return f"{text} for {now - first:.0f} s"
        return None


def watchdog_stop(wdir, reason, log):
    now = datetime.now(timezone.utc).replace(microsecond=0)
    stops = [t for t in watchdog_stops() if now - t < timedelta(days=2)] + [now]
    (state_dir() / "watchdog-stops").write_text("".join(f"{t.isoformat()}\n" for t in stops))
    with open(log, "a", encoding="utf-8") as f:
        f.write(f"{now.isoformat()} watchdog stopped the machine: {reason}\n")
    return Stop(3, f"not run: watchdog stopped the machine: {reason}")


def qemu_command(run_dir, disk, cds, serial, reboot):
    # A run's copy is thrown away, so the machine need not wait until each write is on the disk.
    cache = "writeback" if reboot else "unsafe"
    cmd = ["qemu-system-x86_64", "-name", f"jsr-windows,process=jsr-windows", "-machine", "q35,accel=kvm",
           "-cpu", "host,hv_relaxed,hv_spinlocks=0x1fff,hv_vapic,hv_time", "-smp", "4", "-m", "6G",
           "-nodefaults", "-nic", "none", "-vga", "std", "-display", "none", "-monitor", "none",
           "-serial", f"file:{serial}", "-rtc", "base=utc", "-run-with", "exit-with-parent=on",
           "-qmp", f"unix:{run_dir / 'qmp'},server=on,wait=off",
           "-drive", f"file={disk},if=none,id=sys,format=qcow2,cache={cache},discard=unmap",
           "-device", "ide-hd,drive=sys,bus=ide.0,bootindex=0"]
    for i, cd in enumerate(cds):
        cmd += ["-drive", f"file={cd},if=none,id=cd{i},media=cdrom,readonly=on,format=raw",
                "-device", f"ide-cd,drive=cd{i},bus=ide.{i + 1}" + (",bootindex=1" if i == 0 else "")]
    if not reboot:
        cmd.append("-no-reboot")
    return cmd


def screendump(run_dir, out):
    """Best effort picture of the screen through QMP, for a failed build's log."""
    try:
        with socket.socket(socket.AF_UNIX) as s:
            s.settimeout(10)
            s.connect(str(run_dir / "qmp"))
            f = s.makefile("rw")
            f.readline()
            for cmd in ({"execute": "qmp_capabilities"},
                        {"execute": "screendump", "arguments": {"filename": str(out), "format": "png"}}):
                f.write(json.dumps(cmd) + "\n")
                f.flush()
                f.readline()
    except OSError:
        pass


class Machine:
    """One QEMU process started by this command, and a sentinel in its own session that stops it
    and removes the run folder if this command dies without doing so (even by SIGKILL)."""

    def __init__(self, cmd, run_dir, lock_fd, log):
        self.run_dir = run_dir
        self.dog = Watchdog()
        self.sentinel = subprocess.Popen(
            [sys.executable, "-I", "-B", str(Path(__file__).resolve()), "--sentinel", str(run_dir)],
            stdin=subprocess.PIPE, text=True, start_new_session=True, pass_fds=(lock_fd,))
        self.proc = subprocess.Popen(cmd, stdin=subprocess.DEVNULL, stdout=log, stderr=log,
                                     start_new_session=True)
        self.sentinel.stdin.write(f"{self.proc.pid}\n")
        self.sentinel.stdin.flush()

    def wait(self, deadline):
        """The machine's exit status, None at the deadline, or a watchdog reason (str)."""
        while time.monotonic() < deadline:
            try:
                return self.proc.wait(timeout=min(WATCHDOG_EVERY_S, max(0.1, deadline - time.monotonic())))
            except subprocess.TimeoutExpired:
                reason = self.dog.sample()
                if reason:
                    self.stop()
                    return reason
        return None

    def stop(self):
        if self.proc.poll() is None:
            self.proc.terminate()
            try:
                self.proc.wait(timeout=10)
            except subprocess.TimeoutExpired:
                self.proc.kill()
                self.proc.wait()

    def release(self, keep_dir=False):
        self.stop()
        if not keep_dir:
            shutil.rmtree(self.run_dir, ignore_errors=True)
        try:
            self.sentinel.stdin.write("done\n")
            self.sentinel.stdin.close()
        except OSError:
            pass
        self.sentinel.wait()


def sentinel(run_dir):
    signal.signal(signal.SIGINT, signal.SIG_IGN)
    signal.signal(signal.SIGHUP, signal.SIG_IGN)
    pid, done = None, False
    for line in sys.stdin:
        line = line.strip()
        if line == "done":
            done = True
        elif line.isdigit():
            pid = int(line)
    if done:
        return 0
    if pid is not None:
        stop_pid(pid, run_dir)
    shutil.rmtree(run_dir, ignore_errors=True)
    return 0


def stop_pid(pid, run_dir):
    """Stops pid only while it is still the QEMU process of run_dir (its command line names it)."""
    def ours():
        try:
            return str(run_dir).encode() in Path(f"/proc/{pid}/cmdline").read_bytes()
        except OSError:
            return False
    for sig, wait in ((signal.SIGTERM, 10), (signal.SIGKILL, 10)):
        if not ours():
            return
        try:
            os.kill(pid, sig)
        except ProcessLookupError:
            return
        for _ in range(wait * 10):
            if not ours():
                return
            time.sleep(0.1)


def keep_logs(logs):
    files = sorted(logs.glob("*"), key=lambda p: p.stat().st_mtime)
    for old in files[:-KEEP_LOGS * 2]:
        old.unlink(missing_ok=True)


def clear_stale(wdir):
    """Run folders left by a run whose sentinel was killed too; we hold the lock, so none is live."""
    for stale in wdir.glob("run-*"):
        if stale.is_dir():
            shutil.rmtree(stale, ignore_errors=True)
    shutil.rmtree(wdir / "building", ignore_errors=True)


# ---------------------------------------------------------------- building the base machine

def build(image):
    image = Path(image).resolve()
    if not image.is_file():
        raise Stop(2, f"broken: install image missing: {image}")
    wdir = windows_dir()
    lock = take_lock()
    min_disk = max(BUILD_DISK_FLOOR_GB, env_number("JSR_WINDOWS_MIN_DISK_GB", 0))
    admit(wdir, min_disk, extra_paths=("/",))
    clear_stale(wdir)
    logs = wdir / "logs"
    logs.mkdir(exist_ok=True)
    stamp = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%SZ")
    work = wdir / "building"
    (work / "answer").mkdir(parents=True)
    build_id = f"{stamp}-{secrets.token_hex(4)}"
    answer = (GUEST / "autounattend.xml").read_text(encoding="utf-8").replace("@BUILD_ID@", build_id)
    (work / "answer/autounattend.xml").write_text(answer, encoding="utf-8")
    shutil.copy(GUEST / "boot.ps1", work / "answer/jsr-boot.ps1")
    subprocess.run(["genisoimage", "-quiet", "-J", "-r", "-V", "JSRSETUP", "-o", str(work / "answer.iso"),
                    str(work / "answer")], check=True)
    disk = work / "base.qcow2"
    subprocess.run(["qemu-img", "create", "-q", "-f", "qcow2", str(disk), "80G"], check=True)
    serial = work / "serial.log"
    log_path = logs / f"build-{stamp}.log"
    print(f"windows build {build_id} from {image}", flush=True)
    with open(work / "qemu.log", "wb") as qlog:
        machine = Machine(qemu_command(work, disk, [image, work / "answer.iso"], serial, reboot=True),
                          work, lock, qlog)
    start = time.monotonic()
    deadline = start + BUILD_LIMIT_S
    status = None
    try:
        while status is None and time.monotonic() < deadline:
            status = machine.wait(min(deadline, time.monotonic() + 300))
            if isinstance(status, str):
                raise watchdog_stop(wdir, status, logs / "watchdog.log")
            if status is None:
                size = disk.stat().st_blocks * 512 / 2**30
                print(f"building: {(time.monotonic() - start) / 60:.0f} min, disk {size:.1f} GB", flush=True)
        if status is None:
            screendump(work, logs / f"build-{stamp}.png")
        machine.stop()
        text = serial.read_text(errors="replace") if serial.exists() else ""
        if status is None:
            raise Stop(2, f"broken: the install did not finish within {BUILD_LIMIT_S} s "
                          f"(screen in {logs}/build-{stamp}.png)")
        if f"JSR IDLE {build_id} tester" not in text:
            raise Stop(2, f"broken: the machine stopped (status {status}) without reporting ready; see {log_path}")
        subprocess.run(["qemu-img", "check", "-q", str(disk)], check=True)
        disk.chmod(0o444)
        info = {"build": build_id, "image": str(image), "image_bytes": image.stat().st_size,
                "built": stamp, "minutes": round((time.monotonic() - start) / 60)}
        (work / "base.json").write_text(json.dumps(info, indent=1) + "\n")
        old = wdir / "base.qcow2"
        if old.exists():
            old.chmod(0o644)
        os.replace(disk, old)
        os.replace(work / "base.json", wdir / "base.json")
        keep_logs(logs)
        print(f"windows: built {build_id} in {info['minutes']} min: {wdir / 'base.qcow2'}")
        return 0
    finally:
        machine.stop()
        log_path.write_text("serial:\n" + (serial.read_text(errors="replace") if serial.exists() else "")
                            + "\nqemu:\n" + (work / "qemu.log").read_text(errors="replace"))
        machine.release()


# ---------------------------------------------------------------- running the tests

def cargo_tests(packages, target):
    """Builds the test programs offline; returns Cargo's compiler-artifact messages."""
    cmd = ["cargo", "test", "--offline", "--no-run", "--message-format", "json"]
    cmd += [a for p in packages for a in ("-p", p)] if packages else ["--workspace"]
    env = dict(os.environ)
    if target:
        cmd += ["--target", target]
        env[f"CARGO_TARGET_{target.upper().replace('-', '_')}_LINKER"] = LINKER
        env["JSR_TEST_MODEL_CURL"] = "C:/" + MODEL_TOOL
    proc = subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, env=env)
    if proc.returncode != 0:
        sys.stderr.write(proc.stderr[-4000:])
        raise Stop(2, f"broken: the tests do not build for {target or 'this machine'}")
    return [m for m in map(json.loads, proc.stdout.splitlines())
            if m.get("reason") == "compiler-artifact" and m.get("executable")]


def program_key(artifact):
    t = artifact["target"]
    part = Path(artifact["manifest_path"]).parent.name
    kind = t["kind"][0]
    return part, {"lib": "lib", "bin": f"bin-{t['name']}"}.get(kind, t["name"])


def test_names(listing):
    return [line[:-len(": test")] for line in listing.splitlines() if line.endswith(": test")]


def host_lists(artifacts):
    lists = {}
    for a in artifacts:
        if a["profile"]["test"]:
            out = subprocess.run([a["executable"], "--list"], cwd=Path(a["manifest_path"]).parent,
                                 stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, timeout=120)
            lists[program_key(a)] = set(test_names(out.stdout))
    return lists


def read_left_out():
    table = {}
    for line in LEFT_OUT.read_text(encoding="utf-8").splitlines():
        if line.strip() and not line.startswith("#"):
            part, program, test, reason = line.split("\t", 3)
            table[(part, program, test)] = reason
    return table


def make_bundle(run_dir, number, timeout, programs, executables, repo, left_out):
    """The read-only disc: the guest script, the run's facts, and the tree laid out at its own
    path (crates/ as in the working tree, every built executable) so compiled-in paths resolve."""
    b = run_dir / "bundle"
    (b / "skip").mkdir(parents=True)
    (b / "run.txt").write_text(f"{number}\n{min(PROGRAM_LIMIT_S, int(timeout))}\n{OUTPUT_CAP}\n")
    shutil.copy(GUEST / "guest.ps1", b / "guest.ps1")
    rows = []
    for i, (key, a) in enumerate(programs):
        rows.append(f"{i}\t{a['executable']}\t{Path(a['manifest_path']).parent}")
        skips = [test for (part, program, test) in left_out if (part, program) == key]
        (b / f"skip/{i}.txt").write_text("".join(f"{s}\n" for s in skips))
    (b / "programs.tsv").write_text("".join(f"{r}\n" for r in rows))
    grafts = [f"/={b}", f"tree{repo}/crates/={repo}/crates/"]
    grafts += [f"tree{e}={e}" for e in sorted(executables)]
    # The guest has no Rust compiler. Supply the same offline fixture native tests build.
    if any(key in (("api", "lib"), ("jsr", "model_fetch")) for key, _ in programs):
        tool = run_dir / "model_curl.exe"
        source = repo / "crates/api/tests/data/model_curl.rs"
        cmd = [os.environ.get("RUSTC", "rustc"), "--edition=2024", "--target", TARGET,
               "-C", f"linker={LINKER}", str(source), "-o", str(tool)]
        if subprocess.run(cmd).returncode:
            raise Stop(2, "broken: the model fetch test fixture did not build")
        grafts.append(f"tree/{MODEL_TOOL}={tool}")
    (run_dir / "grafts").write_text("".join(f"{g}\n" for g in grafts))
    iso = run_dir / "bundle.iso"
    proc = subprocess.run(["genisoimage", "-quiet", "-udf", "-iso-level", "3", "-D", "-J", "-joliet-long", "-r",
                           "-V", "JSRBUNDLE", "-graft-points", "-path-list", str(run_dir / "grafts"),
                           "-o", str(iso)], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    if proc.returncode != 0:
        sys.stderr.write(proc.stdout[-4000:])
        raise Stop(2, "broken: the bundle disc could not be made")
    return iso


def read_serial(text):
    """The guest's JSR lines: statuses, base64 outputs, start, end and errors."""
    got = {"status": {}, "data": {}, "cut": {}, "stale": None, "start": None, "end": None, "error": None}
    for line in text.splitlines():
        line = line.strip("\r\n\0 ")
        if not line.startswith("JSR "):
            continue
        f = line.split(" ")
        tag = f[1]
        if tag == "START":
            got["start"] = f[2:]
        elif tag == "END":
            got["end"] = f[2:]
        elif tag in ("STALE", "ERROR"):
            got[tag.lower()] = " ".join(f[2:])
        elif tag in ("LIST", "IGNORED", "RUN") and len(f) == 4:
            got["status"][(tag, int(f[2]))] = f[3]
        elif "-" in tag and len(f) >= 4:
            key = (tag, int(f[2]))
            if f[3] == "CUT":
                got["cut"][key] = f[4]
            else:
                got["data"][key] = got["data"].get(key, "") + f[3]
    return got


def output(got, tag, i):
    try:
        return base64.b64decode(got["data"].get((tag, i), "")).decode("utf-8", "replace").lstrip("﻿")
    except ValueError:
        return ""


def judge(programs, host, left_out, got):
    """One line per test; returns (lines, passed, failed, left out)."""
    lines, counts = [], {"passed": 0, "failed": 0, "left out": 0}

    def say(part, program, test, outcome):
        counts["left out" if outcome.startswith("left out") else outcome.split(":")[0]] += 1
        lines.append(f"{part} {program} {test} {outcome}")

    for i, (key, _a) in enumerate(programs):
        part, program = key
        list_status = got["status"].get(("LIST", i))
        run_status = got["status"].get(("RUN", i))
        windows = test_names(output(got, "LIST-OUT", i)) if list_status == "0" else []
        ignored = set(test_names(output(got, "IGNORED-OUT", i)))
        results = {}
        for row in output(got, "RUN-LINES", i).splitlines():
            m = re.match(r"test (\S+) \.\.\. (.*)$", row.strip())
            if m:
                results[m.group(1)] = "ok" if m.group(2).endswith("ok") else (
                    "FAILED" if m.group(2).endswith("FAILED") else m.group(2))
        if list_status is None:
            why = "did not run (the run ended before this program)"
        elif list_status != "0":
            why = f"its test list could not be read (status {list_status})"
        elif run_status is None:
            why = "did not run (the run ended during this program)"
        elif run_status == "timeout":
            why = f"did not finish: the program was stopped at {PROGRAM_LIMIT_S} s"
        elif run_status == "nostart":
            why = "the program did not start"
        else:
            why = f"no result (the program ended with status {exit_text(run_status)})"
        names = sorted(set(windows) | host.get(key, set()))
        if not names and list_status != "0":
            say(part, program, "*", f"failed: {why}")
        known = set(windows)
        for test in names:
            if test not in known and list_status == "0":
                say(part, program, test, "left out: compiled for Unix only, not in the Windows build")
            elif test in ignored:
                say(part, program, test, "left out: marked #[ignore] in the code, not run on Linux either")
            elif (part, program, test) in left_out:
                say(part, program, test, f"left out: {left_out[(part, program, test)]}")
            elif results.get(test) == "ok":
                say(part, program, test, "passed")
            elif results.get(test) == "FAILED":
                say(part, program, test, "failed")
            else:
                say(part, program, test, f"failed: {why}")
        for (lp, lprog, ltest) in left_out:
            if (lp, lprog) == key and list_status == "0" and ltest not in known:
                say(part, program, ltest, "failed: named in tools/windows/left-out.tsv, not in the Windows build")
        if (run_status not in (None, "0", "timeout", "nostart")
                and not any(results.get(t) == "FAILED" for t in names)):
            say(part, program, "*", f"failed: the program ended with status {exit_text(run_status)}")
    return lines, counts


def exit_text(status):
    try:
        n = int(status)
    except ValueError:
        return status
    return f"{n} (0x{n & 0xFFFFFFFF:08X})" if n < 0 or n > 255 else str(n)


def git(repo, *args):
    return subprocess.run(["git", *args], cwd=repo, stdout=subprocess.PIPE, text=True, check=True).stdout.strip()


def run(argv):
    parts = []
    args = list(argv)
    while args:
        a = args.pop(0)
        if a == "-p" and args:
            parts.append(args.pop(0))
        else:
            raise Stop(2, f"broken: unknown argument {a!r}; usage: tools/windows.sh [-p <part>]... | build <image>")
    repo = Path.cwd().resolve()
    if not (repo / "Cargo.toml").is_file() or not (repo / "crates").is_dir():
        raise Stop(2, "broken: run from the repository root")
    commit = git(repo, "rev-parse", "HEAD")
    state = "dirty" if git(repo, "status", "--porcelain") else "clean"
    meta = json.loads(subprocess.check_output(["cargo", "metadata", "--offline", "--no-deps", "--format-version", "1"],
                                              cwd=repo, text=True))
    package_of = {Path(p["manifest_path"]).parent.name: p["name"] for p in meta["packages"]}
    unknown = [p for p in parts if p not in package_of]
    wdir = windows_dir()
    number = "-"
    try:
        if unknown:
            raise Stop(2, f"broken: no such part: {' '.join(unknown)} (parts: {' '.join(sorted(package_of))})")
        lock = take_lock()
        counter = wdir / "run-number"
        number = str(int(counter.read_text() or 0) + 1 if counter.exists() else 1)
        counter.write_text(number + "\n")
    finally:
        print(f"windows run {number} commit {commit} {state}", flush=True)
    base, info_path = wdir / "base.qcow2", wdir / "base.json"
    if not base.is_file() or not info_path.is_file():
        raise Stop(2, f"broken: the base machine is missing in {wdir}; "
                      "build it with tools/windows.sh build <install image>")
    timeout = env_number("JSR_WINDOWS_TIMEOUT", 3600)
    min_disk = env_number("JSR_WINDOWS_MIN_DISK_GB", 20)
    admit(wdir, min_disk)
    clear_stale(wdir)
    check = subprocess.run(["qemu-img", "check", "-q", str(base)], stdout=subprocess.PIPE,
                           stderr=subprocess.STDOUT, text=True)
    try:
        build_id = json.loads(info_path.read_text())["build"]
    except (ValueError, KeyError):
        build_id = None
    if check.returncode != 0 or not build_id:
        raise Stop(2, f"broken: the saved state cannot be used ({base}: {check.stdout.strip() or 'no build id'})")
    packages = [package_of[p] for p in parts]
    print("windows: building the tests", file=sys.stderr, flush=True)
    artifacts = cargo_tests(packages, TARGET)
    programs = [(program_key(a), a) for a in artifacts if a["profile"]["test"]]
    host = host_lists(cargo_tests(packages, None))
    left_out = {k: v for k, v in read_left_out().items() if not parts or k[0] in parts}
    run_dir = wdir / f"run-{number}"
    run_dir.mkdir()
    logs = wdir / "logs"
    logs.mkdir(exist_ok=True)
    machine = None
    try:
        iso = make_bundle(run_dir, number, timeout, programs, [a["executable"] for a in artifacts],
                          repo, left_out)
        overlay = run_dir / "overlay.qcow2"
        subprocess.run(["qemu-img", "create", "-q", "-f", "qcow2", "-b", str(base), "-F", "qcow2",
                        str(overlay)], check=True)
        admit(wdir, min_disk)
        serial = run_dir / "serial.log"
        print(f"windows: machine starting ({len(programs)} test programs)", file=sys.stderr, flush=True)
        started = time.monotonic()
        with open(run_dir / "qemu.log", "wb") as qlog:
            machine = Machine(qemu_command(run_dir, overlay, [iso], serial, reboot=False), run_dir, lock, qlog)
        status = machine.wait(started + timeout)
        machine.stop()
        if isinstance(status, str):
            (logs / f"run-{number}.log").write_text(
                f"windows run {number} commit {commit} {state}: watchdog: {status}\nserial:\n"
                + (serial.read_text(errors="replace") if serial.exists() else ""))
            keep_logs(logs)
            raise watchdog_stop(wdir, status, logs / "watchdog.log")
        text = serial.read_text(errors="replace") if serial.exists() else ""
        qemu_out = (run_dir / "qemu.log").read_text(errors="replace").strip()
        got = read_serial(text)
        lines, counts = judge(programs, host, left_out, got)
        broken = None
        if got["start"] is None:
            if status is None:
                broken = f"the machine did not answer within {timeout:g} s"
            elif status != 0:
                broken = f"the machine could not be started: {qemu_out.splitlines()[-1] if qemu_out else status}"
            else:
                broken = "the machine stopped without answering"
        elif got["start"][:2] != [number, build_id]:
            broken = (f"the machine answered as run {got['start'][0]} of base {got['start'][1:2]}, "
                      f"expected run {number} of base {build_id}")
        elif got["stale"]:
            broken = f"the machine did not start from the saved state: {got['stale']} left by an earlier run"
        elif got["error"]:
            broken = f"the guest's runner failed: {got['error']}"
        elif got["end"] != [number, str(len(programs))]:
            broken = (f"the run did not finish within {timeout:g} s" if status is None
                      else "the machine stopped before the run finished")
        elif not any(l.endswith(" passed") or " failed" in l for l in lines):
            lines.append("* * * failed: no test ran")
            counts["failed"] += 1
        summary = (f"windows: broken: {broken}" if broken else
                   f"windows: {counts['passed']} passed, {counts['failed']} failed, {counts['left out']} left out")
        report = "\n".join(lines + [summary])
        print(report, flush=True)
        took = round(time.monotonic() - started)
        (logs / f"run-{number}.log").write_text(
            f"windows run {number} commit {commit} {state}; machine {took} s\n{report}\n"
            f"\nqemu:\n{qemu_out}\nserial:\n{text}")
        keep_logs(logs)
        print(f"windows: machine time {took} s; log {logs / f'run-{number}.log'}", file=sys.stderr, flush=True)
        if broken:
            return 2
        return 1 if counts["failed"] else 0
    finally:
        if machine is not None:
            machine.release()
        else:
            shutil.rmtree(run_dir, ignore_errors=True)


def main(argv):
    if argv[:1] == ["--sentinel"]:
        return sentinel(Path(argv[1]))
    try:
        if argv[:1] == ["build"]:
            if len(argv) != 2:
                raise Stop(2, "broken: usage: tools/windows.sh build <install image>")
            return build(argv[1])
        return run(argv)
    except Stop as stop:
        print(f"windows: {stop.line}", flush=True)
        return stop.status


def on_signal(signum, _frame):
    raise Stop(2, f"broken: stopped by signal {signum}")


if __name__ == "__main__":
    for s in (signal.SIGINT, signal.SIGTERM, signal.SIGHUP):
        signal.signal(s, on_signal)
    sys.exit(main(sys.argv[1:]))
