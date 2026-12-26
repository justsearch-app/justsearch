#!/usr/bin/env python3
"""Offline affected-part selection and runners for fast, planted and slow checks."""
import concurrent.futures
import contextlib
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import time
from collections import Counter

sys.path.insert(0, str(Path(__file__).resolve().parent))
import workers


AT_ONCE = min(6, len(os.sched_getaffinity(0)))
# The window is only built when asked for. What else the feature brings into the parts below it comes along.
WINDOW = {"jsr": ("--bin", "letter"), "jsr-settings": ("--test", "settings"), "jsr-sys": ("--lib",)}
# What these look at is the disk itself, which memory has no number for: their files always stand on it.
ON_DISK = {"folder_absence", "gone_state", "personal"}
WINDOW_FILES = ("crates/jsr/src/bin/letter/", "crates/jsr/visual/")


def run(args, **kwargs):
    return subprocess.run(args, check=True, stdout=subprocess.PIPE, text=True, **kwargs).stdout


def changed_paths(commit):
    # Capture paths before Cargo can normalise Cargo.lock while reading its graph.
    paths = set()
    if commit:
        # Union the three layers: an unstaged edit may undo a staged/committed one.
        for revision in ([commit, "HEAD"], ["--cached"], []):
            paths.update(run(["git", "diff", "--name-only", "--no-renames", "-z", *revision, "--"]).split("\0"))
        paths.update(run(["git", "ls-files", "--others", "--exclude-standard", "-z"]).split("\0"))
        paths.discard("")
    return paths


def fault_table(script):
    """Split the one literal workspace table from the surrounding shell code."""
    marker = b"\npython3 -I -B tools/checks.py plants \"$@\" <<'FAULTS'\n"
    if script.count(marker) != 1:
        return None
    before, body = script.split(marker)
    rows, end, after = body.partition(b"\nFAULTS\n")
    if not end:
        return None
    lines = rows.split(b"\n")
    if not all(re.fullmatch(rb"[A-Za-z0-9_-]+ [A-Za-z0-9_-]+ [A-Za-z0-9_:]+", row) for row in lines):
        return None
    return (before, after), lines


def added_owners(base):
    """Narrow only for insertions into the literal ordinary fault list, at every layer."""
    path = "tools/planted.sh"
    # Refuse mode changes, symlinks, missing files and unmerged index entries.
    for ref in (base, "HEAD"):
        if not run(["git", "ls-tree", ref, "--", path]).startswith("100755 blob "):
            return None
    index = run(["git", "ls-files", "-s", "--", path])
    if not re.fullmatch(r"100755 [0-9a-f]+ 0\ttools/planted\.sh\n", index):
        return None
    file = Path(path)
    if file.is_symlink() or not file.is_file() or not os.access(file, os.X_OK):
        return None
    versions = [subprocess.check_output(["git", "cat-file", "blob", ref + ":" + path])
                for ref in (base, "HEAD", "")]
    versions.append(file.read_bytes())
    owners = set()
    previous = None
    shell = None
    for script in versions:
        table = fault_table(script)
        if table is None:
            return None
        context, lines = table
        if shell is not None and shell != context:
            return None
        shell = context
        # The old list must be an ordered subsequence. Reject even a duplicate insertion.
        if len(set(lines)) != len(lines):
            return None
        if previous is None:
            previous = lines
            continue
        i = 0
        for line in lines:
            if i < len(previous) and line == previous[i]:
                i += 1
            else:
                owners.add(line.split()[0].decode("ascii"))
        if i != len(previous):
            return None
        previous = lines
    return owners or None


def workspace_parts():
    metadata = json.loads(run(["cargo", "metadata", "--offline", "--locked", "--format-version", "1"]))
    return metadata, {p["id"]: p for p in metadata["packages"] if p["id"] in metadata["workspace_members"]}


def selected(base, paths, focus=None):
    metadata, parts = workspace_parts()
    root = Path(metadata["workspace_root"])
    by_dir = {str(Path(p["manifest_path"]).parent.relative_to(root)): pid for pid, p in parts.items()}
    by_name = {p["name"]: pid for pid, p in parts.items()}
    reasons = {}
    if focus:
        reasons = {by_name[name]: "focused fault" for name in focus if name in by_name}
    elif base:
        for path in sorted(paths):
            if path == "README.md":
                continue
            if path == "tools/planted.sh":
                owners = added_owners(base)
                if owners and owners <= by_name.keys():
                    for owner in owners:
                        reasons[by_name[owner]] = "added fault: " + path
                    continue
            directory = "/".join(path.split("/")[:2])
            if directory not in by_dir or len(path.split("/")) < 3:
                reasons = {pid: f"workspace change: {path}" for pid in parts}
                break
            reasons[by_dir[directory]] = f"changed: {path}"
        changed = True
        while changed:
            changed = False
            for node in metadata["resolve"]["nodes"]:
                if node["id"] in parts and node["id"] not in reasons:
                    dependencies = sorted(d for d in node["dependencies"] if d in reasons)
                    if dependencies:
                        reasons[node["id"]] = "depends on " + parts[dependencies[0]]["name"]
                        changed = True
    else:
        reasons = {pid: "full check" for pid in parts}
    chosen = sorted((p for pid, p in parts.items() if pid in reasons), key=lambda p: p["manifest_path"])
    print("parts: " + (", ".join(Path(p["manifest_path"]).parent.name for p in chosen) or "none"), flush=True)
    for p in chosen:
        print(f"  {p['name']}: {reasons[p['id']]}", flush=True)
    return chosen, by_name.keys()


def test_lines(output):
    return re.findall(r"^test .+ \.\.\. .+$", output, re.MULTILINE)


def checked_output(args, **kwargs):
    result = subprocess.run(args, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, **kwargs)
    if result.returncode:
        print(result.stdout, flush=True)
        raise RuntimeError(f"command failed ({result.returncode}): {' '.join(args)}")
    return result.stdout


def capture(args, **kwargs):
    # On interruption stop helpers while their parent is still attached.
    # subprocess.run would reap that parent before stopping() could find them.
    with subprocess.Popen(args, stdout=subprocess.PIPE, text=True, **kwargs) as child, workers.stopping():
        stdout, _ = child.communicate()
        return subprocess.CompletedProcess(args, child.returncode, stdout)


def built_programs(parts, *options):
    """What cargo builds for the parts' tests: its messages for every program, tests and others."""
    args = ["cargo", "test", "--offline", "--no-run", "--message-format=json-render-diagnostics", *options]
    for part in parts:
        args += ["-p", part["name"]]
    build = capture(args)
    build.check_returncode()
    artifacts = [json.loads(line) for line in build.stdout.splitlines()]
    return [a for a in artifacts if a.get("reason") == "compiler-artifact" and a.get("executable")]


def test_binaries(parts, *options):
    binaries = {p["id"]: {} for p in parts}
    for artifact in built_programs(parts, *options):
        if artifact["profile"]["test"] and artifact["package_id"] in binaries:
            binaries[artifact["package_id"]][artifact["executable"]] = artifact["target"]
    return binaries


def surroundings(built, env):
    """What a test can meet besides its own program, without the window's files and with them: the day, the system
    and its packages, the variables that steer programs, every file of the parts, every program built so far and
    whether the window is one of them. The programs under test look for that and never read it."""
    steering = re.compile(r"(PATH|TZ|TMPDIR|LANG|LC_\w+|LANGUAGE|JSR_\w+|XDG_\w+_DIRS|RUST_\w+)")
    facts = [time.strftime("%F"), *os.uname(), *(f"{k}={v}" for k, v in sorted(env.items()) if steering.fullmatch(k)),
             (built / "letter").exists()]
    listed = run(["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard", "crates"]).split("\0")
    programs = [str(p) for place in (built, built / "examples") for p in place.glob("*")
                if p.is_file() and (os.access(p, os.X_OK) or p.suffix == ".txt") and p.stem != "letter"
                and not re.search(r"-[0-9a-f]{16}$", p.name)]  # cargo's own copies, also of builds with faults
    outside = [*sorted(programs), "tools/checks.py", "/etc/localtime", "/var/lib/dpkg/status"]
    keys = []
    # Whoever names the window's folder may read it.
    named = [n for n in listed if n.endswith(".rs") and not n.startswith(WINDOW_FILES)
             and Path(n).is_file() and any(f.split("/", 2)[2] in Path(n).read_text() for f in WINDOW_FILES)]
    for without in (() if named else WINDOW_FILES, ()):
        key = hashlib.sha256(repr(facts).encode())
        for name in [*(n for n in sorted(set(listed)) if n and not n.startswith(without)), *outside]:
            path = Path(name)
            key.update(repr((name, path.is_file() and (path.stat().st_mode, hashlib.sha256(path.read_bytes()).hexdigest()))).encode())
        keys.append(key.hexdigest())
    return keys


def tests(parts, base):
    """All test programs of the parts, side by side. Against a commit each runs once, and not at all if it passed today
    with everything it can meet unchanged. Without one all run, once with their files on the disk and once with them in
    memory, and every test must end the same."""
    if not parts:
        print("tests: no affected parts")
        return
    start = time.monotonic()
    names = {}
    window = [([p], (*WINDOW[p["name"]], "--features", "letter")) for p in parts if p["name"] in WINDOW]
    for chosen, options in [(parts, ()), *window]:
        folders = {p["id"]: (p["name"], Path(p["manifest_path"]).parent) for p in chosen}
        for artifact in built_programs(chosen, *options):
            if artifact["profile"]["test"] and artifact["package_id"] in folders:
                part, folder = folders[artifact["package_id"]]
                names[artifact["executable"]] = (part, artifact["target"]["name"] + ("+window" if options else ""), folder)
    print(f"tests built: {time.monotonic() - start:.1f} s", flush=True)
    built = Path(json.loads(run(["cargo", "metadata", "--offline", "--no-deps", "--format-version", "1"]))["target_directory"], "debug")
    kept = built.with_name("passed")
    kept.mkdir(exist_ok=True)
    for old in kept.iterdir():
        if old.stat().st_mtime < time.time() - 86400:
            old.unlink()
    turns = (1,) if base else (1, 2)
    outcomes = {turn: Counter() for turn in turns}
    seconds, failed, unchanged = Counter(), [], 0
    with shielded() as env, in_memory() as memory:
        plain, whole = surroundings(built, env)
        # Where its last run has its files belongs to what a pass says.
        place = {exe: {} if name in ON_DISK else memory for exe, (_, name, _) in names.items()}
        records = {exe: kept / hashlib.sha256((name + str(bool(place[exe])) + (whole if "+" in name else plain)).encode() + Path(exe).read_bytes()).hexdigest()
                   for exe, (_, name, _) in names.items()}
        for exe, record in records.items():
            if base and record.is_file():
                lines = record.read_text().splitlines()
                outcomes[1].update((*names[exe][:2], line) for line in lines)
                unchanged += 1
                print(f"{names[exe][0]} {names[exe][1]}: unchanged since it passed today, {len(lines)} tests", flush=True)

        def begin(item):
            last = place[item[0]] if item[1] == turns[-1] else {}
            return [item[0], "--color", "never"], {"cwd": names[item[0]][2], "env": {**env, **last}}

        def ended(item, result, took):
            exe, turn = item
            part, name, _ = names[exe]
            print(f"{part} {name} ({turn}/{len(turns)}): {took:.1f} s\n{result.stdout}", end="", flush=True)
            outcomes[turn].update((part, name, line) for line in test_lines(result.stdout))
            seconds[part] += took
            if result.returncode:
                failed.append(f"{part} {name} ({result.returncode})")
            elif turn == turns[-1] and not any(f.startswith(f"{part} {name} (") for f in failed):
                records[exe].write_text("\n".join(test_lines(result.stdout)))

        chains = [[(exe, turn) for turn in turns] for exe in names if not (base and records[exe].is_file())]
        # What runs now decides: an earlier pass counts no more, however this run ends.
        for (exe, _), *_ in chains:
            records[exe].unlink(missing_ok=True)
        side_by_side(chains, begin, ended)
        for turn in turns:
            libraries = [a for p in parts if any(t["doctest"] and "lib" in t["kind"] for t in p["targets"]) for a in ("-p", p["name"])]
            if libraries:
                result = capture(["cargo", "test", "--offline", "--doc", "--color", "never", *libraries],
                                 env=env, stderr=subprocess.STDOUT)
                print(result.stdout, end="", flush=True)
                outcomes[turn].update(("doctests", "", line) for line in test_lines(result.stdout))
                if result.returncode:
                    failed.append(f"doctests ({result.returncode})")
    for part, took in seconds.most_common():
        print(f"test programs of {part}: {took:.1f} s together", flush=True)
    if failed:
        raise RuntimeError("tests failed: " + ", ".join(sorted(failed)))
    if not outcomes[1] or outcomes[1] != outcomes[turns[-1]]:
        for record in records.values():
            record.unlink(missing_ok=True)
        raise RuntimeError("no test names found, or the test suite gave different results on two runs")
    count = sum(n for (_, _, line), n in outcomes[1].items() if line.endswith(" ... ok"))
    print(f"tests compared by name: {count} passed in both runs" if len(turns) == 2 else
          f"tests: {count} passed, {unchanged} of {len(names)} programs unchanged since they passed today")


@contextlib.contextmanager
def shielded():
    """No test needs a screen, a session or anyone's own settings and indexes, and none may reach those of whoever
    works here. Only the compilers stay where they are."""
    home = Path.home()
    left_out = re.compile(r"JSR_PLANT|DISPLAY|WAYLAND_DISPLAY|XDG_(CONFIG|DATA|STATE|CACHE)_HOME")
    with tempfile.TemporaryDirectory(prefix="jsr-") as folder:
        yield {"CARGO_HOME": str(home / ".cargo"), "RUSTUP_HOME": str(home / ".rustup"),
               **{name: value for name, value in os.environ.items() if not left_out.fullmatch(name)},
               "HOME": folder, "XDG_RUNTIME_DIR": folder, "DBUS_SESSION_BUS_ADDRESS": f"unix:path={folder}/none"}


@contextlib.contextmanager
def in_memory():
    """Tests save again and again and wait for the disk each time, ten times longer than they work. So what they write
    stands in memory where the system has room for it. Killing a program loses nothing there either."""
    place = Path("/dev/shm")
    if not place.is_mount() or shutil.disk_usage(place).free < 4 << 30:
        yield {}
        return
    for old in place.glob("jsr-check-*"):  # left by a run that was itself killed
        if old.stat().st_uid == os.getuid() and old.stat().st_mtime < time.time() - 43200:
            shutil.rmtree(old, ignore_errors=True)
    with tempfile.TemporaryDirectory(prefix="jsr-check-", dir=place) as folder:
        yield {"TMPDIR": folder}


def alone(args, options):
    return capture(args, stderr=subprocess.STDOUT, **options)


def side_by_side(chains, start, ended=lambda item, result, took: None):
    """Run what start() says of each chain's items in order, up to AT_ONCE chains at a time, and tell ended() of
    each, one after the other. An interruption stops all."""
    results = {}
    starting = threading.Lock()
    stopped = threading.Event()

    def follow(chain):
        for item in chain:
            args, options = start(item)
            with starting:
                if stopped.is_set():
                    return
                began = time.monotonic()
                child = subprocess.Popen(args, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, **options)
            with child:
                output, _ = child.communicate()
            results[item] = subprocess.CompletedProcess(args, child.returncode, output)
            with starting:
                ended(item, results[item], time.monotonic() - began)

    pool = concurrent.futures.ThreadPoolExecutor(max_workers=AT_ONCE)
    with workers.stopping():
        try:
            for job in concurrent.futures.as_completed([pool.submit(follow, chain) for chain in chains]):
                job.result()
        except BaseException:
            # Nothing starts any more, so stopping() finds every test that still runs.
            with starting:
                stopped.set()
            raise
        finally:
            pool.shutdown(wait=False, cancel_futures=True)
    return results


def only_alone(owner, result, names, start):
    """Every test of an executable passes without a fault. Those that do so only alone are returned."""
    if not result.returncode and f"test result: ok. {len(names)} passed; 0 failed; 0 ignored;" in result.stdout:
        return set()
    print(result.stdout, flush=True)
    # Side by side, tests with a time budget can miss it. Alone decides.
    passed = test_lines(result.stdout)
    crowded = {name for name in names if f"test {name} ... ok" not in passed}
    for name in sorted(crowded):
        result = alone(*start(name))
        if result.returncode or "test result: ok. 1 passed; 0 failed; 0 ignored;" not in result.stdout:
            print(result.stdout, flush=True)
            raise RuntimeError(f"{owner}: A TEST FAILS OR IS SKIPPED WITHOUT A FAULT")
        print(f"{name}: failed beside the others, passes alone", flush=True)
    return crowded


def in_turn(source):
    """The functions of a test file that reach its lock, a static Mutex<()>, and with it the tests that take turns."""
    names = set(re.findall(r"\bstatic (\w+): [\w:]*Mutex<\(\)>", source))
    functions = [(text.split("(")[0].split("<")[0], set(re.findall(r"\w+", text)))
                 for text in re.split(r"\bfn (?=\w)", source)[1:]]
    while found := {name for name, words in functions if words & names} - names:
        names |= found
    return names


def run_faults(owner, faults, binaries, cwd, env, memory):
    """Each of the (fault, test) pairs makes its test fail, and no build or test of another name stands for it."""
    # Cargo supplies only this build's executables. Index them before running
    # any fault, since the same test name can occur in two different targets.
    targets = {name: [] for _, name in faults}
    for exe in binaries:
        listing = capture([exe, "--list", "--format", "terse"], cwd=cwd, env=env)
        listing.check_returncode()
        for line in listing.stdout.splitlines():
            name, separator, kind = line.rpartition(": ")
            if separator and kind == "test" and name in targets:
                targets[name].append(exe)
    for fault, name in faults:
        if len(targets[name]) != 1:
            raise RuntimeError(f"{fault}: expected one test named {name}, found {len(targets[name])}")
    tests = {}
    for name in sorted(targets):
        tests.setdefault(targets[name][0], []).append(name)
    threads = max(1, (os.cpu_count() or 1) // AT_ONCE)

    def start(item):
        """An executable runs all its tests without a fault, a test alone without one, a pair with its fault."""
        fault, name = item if isinstance(item, tuple) else (None, item)
        exe, names = (name, tests[name]) if name in tests else (targets[name][0], [name])
        place = {} if binaries[exe]["name"] in ON_DISK else memory
        return ([exe, *names, "--exact", "--color", "never", f"--test-threads={threads}"],
                {"cwd": cwd, "env": {**env, **place, **({"JSR_PLANT": fault} if fault else {})}})

    # Faults of one test follow each other, as it may use a place of its own name. So do those of
    # tests that take turns by a lock: in processes of their own the lock would hold nobody.
    chains = {exe: [exe] for exe in tests}
    turns = {exe: in_turn(Path(binaries[exe]["src_path"]).read_text()) for exe in tests}
    for fault, name in dict.fromkeys(faults):
        exe = targets[name][0]
        chains.setdefault((exe,) if name in turns[exe] else name, []).append((fault, name))
    # What takes long begins first.
    results = side_by_side(sorted(chains.values(), key=lambda c: len(tests.get(c[0], c)), reverse=True), start)
    # A test that fails without a fault proves nothing about one. Some tests exist only in
    # this build, so no other check would see them fail.
    crowded = set()
    for exe, names in tests.items():
        crowded |= only_alone(owner, results[exe], names, start)
    for fault, name in faults:
        def noticed(result):
            return result.returncode == 101 and test_lines(result.stdout) == [f"test {name} ... FAILED"]

        # The same with a fault: alone decides.
        by_itself = name in crowded or not noticed(results[fault, name])
        result = alone(*start((fault, name))) if by_itself else results[fault, name]
        if not noticed(result):
            print(result.stdout, flush=True)
            raise RuntimeError(f"PLANT DID NOT FAIL ITS OWN TEST: {fault} / {name}")
        print(f"{fault}: {name} failed" + (", run alone" if by_itself else ""), flush=True)


def plants(parts, workspace, faults):
    for owner, fault, name in faults:
        if owner not in workspace:
            raise RuntimeError(f"unknown part for {fault}: {owner}")
    for part in parts:
        own = [(fault, name) for owner, fault, name in faults if owner == part["name"]]
        if not own:
            continue
        start = time.monotonic()
        with shielded() as env, in_memory() as memory:
            run_faults(part["name"], own, test_binaries([part], "--features", "planted")[part["id"]],
                       Path(part["manifest_path"]).parent, env, memory)
        print(f"planted faults: {part['name']:14} {time.monotonic() - start:.1f} s", flush=True)


def built(name, options, faults):
    """The faults of one part's tests in the build these options of cargo test ask for."""
    parts = [p for p in workspace_parts()[1].values() if p["name"] == name]
    if not parts or not faults or not all(len(row) == 2 for row in faults):
        raise RuntimeError(f"built needs a part and lines of <fault> <test>: {name}")
    with shielded() as env, in_memory() as memory:
        run_faults(name, faults, test_binaries(parts, *options)[parts[0]["id"]], Path(parts[0]["manifest_path"]).parent, env, memory)


def slow(parts, folder, full):
    folder = Path(folder).resolve()
    if not folder.is_dir() or any(folder.iterdir()):
        raise RuntimeError("slow checks need an existing empty temporary folder")
    jobs = []
    for part in parts:
        directory = Path(part["manifest_path"]).parent
        script = directory / "slow/run.sh"
        if not script.is_file():
            print(f"{part['name']}: no slow check", flush=True)
            continue
        work = folder / directory.name
        work.mkdir()
        args = ["sh", str(script), str(work)] + (["--full"] if full else [])
        jobs.append((part["name"], directory.name, args))

    passed = True
    with workers.stopping():
        if full:
            for name, directory, args in jobs:
                print(f"slow: {name} (full)", flush=True)
                start = time.monotonic()
                result = subprocess.run(args)
                print(f"slow: {name}: {time.monotonic() - start:.1f} s; exit {result.returncode}", flush=True)
                passed &= result.returncode == 0
        else:
            running = []
            for name, directory, args in jobs:
                start = time.monotonic()
                log = folder / (directory + ".log")
                with log.open("w") as output:
                    try:
                        process = subprocess.Popen(args, stdout=output, stderr=subprocess.STDOUT)
                    except OSError as error:
                        output.write(str(error) + "\n")
                        process = None
                running.append((name, log, start, process))
            while running:
                for job in running[:]:
                    name, log, start, process = job
                    status = process.poll() if process is not None else 1
                    if status is None:
                        continue
                    print(f"slow: {name} (sample)", flush=True)
                    print(log.read_text(), end="", flush=True)
                    print(f"slow: {name}: {time.monotonic() - start:.1f} s; exit {status}", flush=True)
                    passed &= status == 0
                    running.remove(job)
                if running:
                    time.sleep(0.05)

    return passed


def main():
    start = time.monotonic()
    args = sys.argv[1:]
    usage = "usage: checks.py select|tests|plants [commit] | fault <name> | slow <empty temporary folder> [commit] [--full]"
    usage += " | built <part> <options of cargo test>, with lines of <fault> <test>"
    if not args or args[0] not in ("select", "tests", "plants", "fault", "slow", "built"):
        raise RuntimeError(usage)
    mode = args.pop(0)
    full = mode == "slow" and args[-1:] == ["--full"]
    if full:
        args.pop()
    if mode in ("plants", "fault", "built"):
        # Nobody steps through a planted build, and what only a debugger needs is most of what it writes.
        os.environ.setdefault("CARGO_PROFILE_DEV_DEBUG", "0")
        os.environ.setdefault("CARGO_INCREMENTAL", "0")
    if mode == "built":
        if not args:
            raise RuntimeError(usage)
        built(args[0], args[1:], [tuple(line.split()) for line in sys.stdin if line.strip()])
        print(f"built total: {args[0]} {time.monotonic() - start:.1f} s", flush=True)
        return
    if mode == "slow":
        if not args:
            raise RuntimeError(usage)
        folder = args.pop(0)
    if len(args) > 1:
        raise RuntimeError(usage)
    focus = None
    if mode == "fault":
        if not args:
            raise RuntimeError(usage)
        fault = args.pop()
        table = fault_table(Path("tools/planted.sh").read_bytes())
        if table is None:
            raise RuntimeError("cannot read the ordinary fault table")
        faults = [row.decode("ascii").split() for row in table[1]]
        faults = [row for row in faults if row[1] == fault]
        if not faults:
            raise RuntimeError(f"unknown fault: {fault}")
        focus = {owner for owner, _, _ in faults}
        print(f"development only: {fault} ({len(faults)} registrations)", flush=True)
    elif mode == "plants":
        faults = [line.split() for line in sys.stdin if line.strip()]
    base = args[0] if args else None
    if base is not None:
        base = run(["git", "rev-parse", "--verify", "--end-of-options", base + "^{commit}"]).strip()
    paths = changed_paths(base)
    parts, workspace = selected(base, paths, focus)
    passed = True
    if mode == "tests":
        if not base or any(path.startswith("tools/") for path in paths):
            output = checked_output([sys.executable, "-I", "-B", "tools/rules_self_check.py", "."])
            print(output, end="", flush=True)
        if not base or paths.intersection({"tools/checks.py", "tools/checks_self_test.py"}):
            print(checked_output([sys.executable, "-I", "-B", "tools/checks_self_test.py"]), end="", flush=True)
        if not base or any(path.startswith("tools/runner/") or path == "tools/check.sh" for path in paths):
            print(checked_output([sys.executable, "-I", "-B", "tools/runner/checks/run.py"]), end="", flush=True)
        tests(parts, base)
    elif mode in ("plants", "fault"):
        plants(parts, workspace, faults)
    elif mode == "slow":
        passed = slow(parts, folder, full)
    print(f"{mode} total: {time.monotonic() - start:.1f} s", flush=True)
    if not passed:
        raise RuntimeError("slow checks")


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, RuntimeError, subprocess.CalledProcessError) as error:
        sys.exit(f"CHECK FAILED: {error}")
