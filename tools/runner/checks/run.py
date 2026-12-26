"""Black-box checks for the runner CLI. Run from the repository root."""

from contextlib import contextmanager
from datetime import datetime, timedelta, timezone
import getpass
import gzip
import hashlib
import json
import os
from pathlib import Path
import re
import runpy
import shlex
import shutil
import signal
import stat
import subprocess
import sys
import tempfile
import time


HERE = Path(__file__).resolve().parent
RUNNER = HERE.parent / "runner.py"
PYTHON = sys.executable
DELIVER = range(1, 19)
SHA = re.compile(r"^[0-9a-f]{40,64}$")
UTC = re.compile(r"^\d{4}-\d\d-\d\d[T ]\d\d:\d\d:\d\d(?:\.\d+)?(?:Z|\+00:00)$")


def need(condition, message):
    if not condition:
        raise AssertionError(message)


def atom(value):
    if isinstance(value, dict):
        for child in value.values():
            yield from atom(child)
    elif isinstance(value, list):
        for child in value:
            yield from atom(child)
    else:
        yield value


def digest(content):
    return hashlib.sha256(content).hexdigest()


def snapshot(root):
    """Content and modes, including Git internals, but excluding access times."""
    return {
        str(path.relative_to(root)): (
            stat.S_IMODE(path.lstat().st_mode),
            os.readlink(path) if path.is_symlink() else digest(path.read_bytes()) if path.is_file() else None,
        )
        for path in sorted(root.rglob("*"))
    }


def alive(pid):
    # Defunct children cannot run. Their reaping may depend on the host's PID 1.
    try:
        return Path(f"/proc/{pid}/stat").read_text(errors="replace").rsplit(")", 1)[1].split()[0] != "Z"
    except (FileNotFoundError, ProcessLookupError):  # a process exiting while read gives ESRCH
        return False


def pid_signature(pid):
    try:
        return Path(f"/proc/{pid}/stat").read_text(errors="replace").rsplit(")", 1)[1].split()[19]
    except (FileNotFoundError, PermissionError, ProcessLookupError):
        return None


def await_condition(predicate, message, seconds=4):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        result = predicate()
        if result:
            return result
        time.sleep(0.025)
    raise AssertionError(message)


def json_line(value):
    # These generated values are strings and arrays of strings, valid in both formats.
    return json.dumps(value)


class Call:
    def __init__(self, argv, env, cwd, log):
        self.log = log
        self.started = time.monotonic()
        with log.open("wb") as output:
            self.process = subprocess.Popen(
                [str(a) for a in argv], cwd=cwd, env=env, stdin=subprocess.DEVNULL,
                stdout=output, stderr=subprocess.STDOUT, start_new_session=True,
            )

    def finish(self, limit=9):
        try:
            self.code = self.process.wait(timeout=limit)
        except subprocess.TimeoutExpired:
            raise AssertionError(f"request did not finish within {limit}s: {self.output()[-1200:]}") from None
        self.elapsed = time.monotonic() - self.started
        self.text = self.output()
        return self

    def output(self):
        return self.log.read_text(errors="replace")

    def stop(self):
        try:
            os.killpg(self.process.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
        self.process.wait(timeout=3)

    def record(self, *, cached=False, verdict="passed", code=0):
        prefix = "runner: answered from " if cached else "runner: record "
        lines = self.text.strip().splitlines()
        need(self.code == code and f"runner: verdict {verdict} (exit {code})" in lines and
             bool(lines) and lines[-1].startswith(prefix),
             f"expected {prefix.strip()} ({verdict}, exit {code}), got exit {self.code}: {self.text[-1700:]}")
        path = Path(lines[-1].removeprefix(prefix))
        need(path.is_absolute() and (path / "record.json").is_file(), f"unusable record path {path}")
        return path


class World:
    def __init__(self, root):
        self.root = root
        self.repo = root / "repo"
        self.suite = root / "suite-alpha"
        self.nested = root / "suite-nested"
        self.data = root / "data.txt"
        self.tool = root / "version-probe"
        self.store = root / "store"
        self.observer = root / "observer"
        self.tmp = root / "runner-tmp"
        self.env = {k: v for k, v in os.environ.items()
                    if not k.startswith("GIT_") and k not in ("RUNNER_CHECK_NAMED", "RUNNER_CHECK_EXTRA")}
        self.env.update(GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull, GIT_OPTIONAL_LOCKS="0",
                        TMPDIR=str(self.tmp), CHECK_RUNNER_STORE=str(self.store))
        self.calls = []
        for path in (self.repo, self.suite, self.nested, self.store, self.observer, self.tmp):
            path.mkdir()
        shutil.copyfile(HERE / "fixture.py", self.suite / "fixture.py")
        (self.suite / "unchanged.txt").write_text("a")
        (self.nested / "nested.txt").write_text("a")
        (self.nested / "nested.sh").write_text("printf '%s\\n' 'nested fixture ran once'\n")
        self.data.write_text("a")
        self.tool_version("compiler-probe-v1")
        (self.repo / ".gitignore").write_text("/target/\n/build-output/\n")
        (self.repo / "input.txt").write_text("a")
        self.git("init", "-q")
        self.git("add", ".")
        self.head = self.commit("initial")
        self.tree = self.git("rev-parse", "HEAD^{tree}")

    def git(self, *args):
        return subprocess.check_output(
            ["git", "-c", "user.name=Check Fixture", "-c", "user.email=check@example.invalid",
             "-c", "commit.gpgsign=false", "-c", f"core.hooksPath={os.devnull}", *args],
            cwd=self.repo, env=self.env, text=True, stderr=subprocess.STDOUT, timeout=5,
        ).strip()

    def commit(self, message):
        self.git("commit", "-qm", message, "--allow-empty")
        return self.git("rev-parse", "HEAD")

    def tool_version(self, value):
        self.tool.write_text(f"#!/bin/sh\nprintf '%s\\n' '{value}'\n")
        self.tool.chmod(0o755)

    def command(self, *args, include_tmp=True, comparison=False):
        command = [
            PYTHON, "-I", "-B", "{suite}/fixture.py", "--checkout", "{checkout}",
            "--evidence", "{evidence}", "--suite", "{suite}", "--observer", str(self.observer),
            "--data", str(self.data), *args,
        ]
        if include_tmp:
            command += ["--tmp", "{tmp}"]
        if comparison:
            command += ["--old", "{old_checkout}"]
        return command

    def describe(self, *args, comparison=False, exact=False, timeout=None, limit=None,
                 data=True, nested=True, cases="/rows", case_id=("scenario", "case")):
        description = [
            "command = " + json_line(self.command(*args, comparison=comparison)),
            'results = "results.json"',
            "cases = " + json_line(cases),
            "case_id = " + json_line(case_id),
            'status = "status"',
            'seconds = "elapsed"',
            'keep = ["kept/*"]',
            'env = ["RUNNER_CHECK_NAMED"]',
            'programs = ["target/release/sample-program", "target/release/examples/sample-example", '
            '"target/own-dir/release/sample-other", "build-output/release/examples/sample-custom", '
            '"target/x86_64-unknown-linux-gnu/release/deps/sample-deps"]',
            "tools = " + json_line([f"{self.tool} --version", "python3 --version"]),
        ]
        if data:
            description += ["data = " + json_line([str(self.data)])]
        if nested:
            description += ["nested = " + json_line([str(self.nested)])]
        if exact:
            description += ["commit_id = true"]
        if timeout is not None:
            description += [f"timeout_seconds = {timeout}"]
        if limit is not None:
            description += [f"keep_limit_bytes = {limit}"]
        if comparison:
            script = (
                "from pathlib import Path\n"
                "import subprocess\n"
                "assert not subprocess.check_output(['git', 'status', '--porcelain'])\n"
                "out = Path('target/release/old-program')\n"
                "out.parent.mkdir(parents=True, exist_ok=True)\n"
                "out.write_text(subprocess.check_output(['git', 'rev-parse', 'HEAD'], text=True).strip()"
                " + ':' + Path('input.txt').read_text())\n"
            )
            description += [
                "[comparison]", 'programs = ["target/release/old-program"]',
                "build = " + json_line([PYTHON, "-I", "-B", "-c", script]),
            ]
        (self.suite / "suite.toml").write_text("\n".join(description) + "\n")

    def start(self, *argv, env=None):
        call = Call([PYTHON, "-I", "-B", RUNNER, *argv], self.env | (env or {}),
                    self.root, self.root / f"request-{len(self.calls)}.log")
        self.calls.append(call)
        return call

    def request(self, *options, args=(), suite=None, env=None, wait=True):
        argv = ["run", suite or self.suite, self.repo, *options]
        if args:
            argv += ["--", *args]
        call = self.start(*argv, env=env)
        return call.finish() if wait else call

    def events(self):
        return [json.loads(p.read_text()) for p in self.observer.glob("run-*.json")]

    def records(self, where=None):
        return sorted(path.parent for path in (where or self.store).rglob("record.json"))

    def direct(self):
        evidence = self.root / "direct-evidence"
        evidence.mkdir()
        result = subprocess.run(
            [PYTHON, "-I", "-B", self.suite / "fixture.py", "--checkout", self.repo,
             "--evidence", evidence, "--suite", self.suite],
            cwd=self.suite, env=self.env, capture_output=True, text=True, timeout=5,
        )
        need(result.returncode == 0, f"direct suite failed: {result.stdout} {result.stderr}")
        output = load_results(evidence)
        need(output["observation"]["head"] == self.head and output["rows"][0]["status"] == "OK",
             "direct suite lost its result")
        return output

    def close(self):
        for call in self.calls:
            if call.process.poll() is None:
                call.stop()
        # The absolute observer path is unique to this temporary world. Discover
        # escaped fixture processes even if the runner died before they logged a PID.
        identities = {}
        observer = os.fsencode(self.observer)
        for proc in Path("/proc").glob("[0-9]*"):
            pid = int(proc.name)
            signature = pid_signature(pid)
            try:
                argv = (proc / "cmdline").read_bytes().split(b"\0")
            except (FileNotFoundError, PermissionError, ProcessLookupError):
                continue
            if observer in argv and signature:
                identities[pid] = signature
        for pid, signature in identities.items():
            if pid_signature(pid) == signature and alive(pid):
                try:
                    os.kill(pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
        for pid, signature in identities.items():
            if pid_signature(pid) == signature:
                await_condition(lambda: not alive(pid), f"fixture PID {pid} survived cleanup")

@contextmanager
def world():
    with tempfile.TemporaryDirectory(prefix="runner-check-") as folder:
        w = World(Path(folder))
        try:
            yield w
        finally:
            w.close()


def load_results(path):
    return json.loads((path / "results.json").read_text())


def metadata(record):
    return json.loads((record / "record.json").read_text())


def output(record):
    with gzip.open(record / "output.txt.gz", "rt") as stream:
        return stream.read()


def record_observation(record):
    return load_results(record / "files")["observation"]


def is_within(path, parent):
    return path.resolve().is_relative_to(parent.resolve())


def run_S1(w):
    w.describe("--sleep", "0.4")
    (w.repo / "untracked-input").write_text("local only")
    (w.repo / "input.txt").write_text("edited")
    # The explicit commit must work despite both staged and unstaged changes.
    w.git("add", "input.txt")
    (w.repo / "input.txt").write_text("edited again")
    record = w.request("--commit", w.head, env={"RUNNER_CHECK_NAMED": "key-value-41"}).record()
    event = record_observation(record)
    need(event["head"] == w.head and event["input"] == "a" and event["checkout"] != str(w.repo),
         "suite did not see a clean separate checkout of the requested commit")
    need(w.records() == [record] and len(w.events()) == 1, "expected exactly one run and record")
    need((record / "files/kept/small.txt").read_text() == "retained fixture", "kept file missing")
    need("fixture stdout:" in output(record) and "fixture stderr:" in output(record), "output lost")
    fields = list(atom(metadata(record)))
    rendered = (record / "record.json").read_text()
    for fact in (w.head, w.tree, "key-value-41", "compiler-probe-v1",
                 digest(b"program built from a"), "release", str(w.data), "outside a worker", "--sleep"):
        need(fact.casefold() in rendered.casefold(), f"record has no evidence of {fact!r}")
    need(getpass.getuser() in rendered, "record omits who started it")
    # Added later: the profile of a Cargo example and of a
    # program under a target folder of its own is the profile folder (README: record.json `programs`).
    programs = json.loads(rendered)["programs"]
    # Verification 2 added a Cargo --target-dir layout; the rule is by path alone (README).
    need(len(programs) == 5 and all(p["sha256"] and p["profile"] == "release" for p in programs),
         f"build profiles not read as release: {programs}")
    dates = [datetime.fromisoformat(v) for v in fields if isinstance(v, str) and UTC.fullmatch(v)]
    need(len(dates) >= 2 and min(dates) <= max(dates), "record omits start or end in UTC")
    now = datetime.now(timezone.utc)
    need(all(abs((now - date).total_seconds()) < 60 for date in dates), "record timestamps are stale")


def run_S2(w):
    w.describe("--mode", "failure", "--exit", "7", "--sleep", "0.65")
    first = w.request()
    record = first.record(verdict="failed", code=7)
    second = w.request()
    need(second.record(cached=True, verdict="failed", code=7) == record and len(w.events()) == 1,
         "same key reran or answered from a different record")
    need(second.elapsed <= 5, f"answer took {second.elapsed:.3f}s, limit 5s")
    answer = second.text.splitlines()[:-1]
    answer = "\n".join(answer)
    need((w.head in answer or w.head[:7] in answer) and getpass.getuser() in answer,
         "answer omits maker or ran commit")
    need(re.search(r"\d{4}-\d\d-\d\d", answer) and re.search(r"\d(?:\.\d+)?\s*(?:s\b|seconds?\b)", answer),
         "answer omits date or duration")


def run_S3(w):
    w.describe()
    record = w.request().record()
    second = w.commit("same tree, different commit")
    need(w.tree == w.git("rev-parse", "HEAD^{tree}") and second != w.head, "invalid same-tree fixture")
    answer = w.request("--commit", second)
    need(answer.record(cached=True) == record and len(w.events()) == 1, "tree key uses commit identity")
    need(w.head[:7] in "\n".join(answer.text.splitlines()[:-1]), "answer does not identify actual commit")
    w.describe(exact=True)
    first_exact = w.request("--commit", w.head).record()
    second_exact = w.request("--commit", second).record()
    need(first_exact != second_exact and record_observation(second_exact)["head"] == second,
         "commit-sensitive suite reused a same-tree result")


def linked_suite(w):
    """Added later: the suite argument and a relative data
    path both spelled through a link followed by "..". The command runs in the suite folder the
    system resolves, so relative paths name what the system opens from there."""
    actual = w.root / "actual"
    (actual / "start").mkdir(parents=True)
    (w.root / "jump").symlink_to(actual / "start", target_is_directory=True)
    suite = actual / "linked-suite"
    suite.mkdir()
    (suite / "suite.toml").write_text(
        "command = " + json_line(["sh", "-c", "cat outer-link/../input"]) + "\n"
        + "data = " + json_line(["outer-link/../input"]) + "\n")
    decoy = w.root / "linked-suite"  # what text normalisation of jump/../linked-suite names
    decoy.mkdir()
    decoy_target = w.root / "decoy-target"
    (decoy_target / "inner").mkdir(parents=True)
    (decoy_target / "input").write_text("public decoy")
    (decoy / "outer-link").symlink_to(decoy_target / "inner", target_is_directory=True)
    target = w.root / "linked-target"
    (target / "inner").mkdir(parents=True)
    (suite / "outer-link").symlink_to(target / "inner", target_is_directory=True)
    source = w.root / "linked-value"
    source.write_text("first linked value")
    (target / "input").symlink_to(source)
    spelled = w.root / "jump/../linked-suite"
    need((spelled / "outer-link/../input").read_text() == "first linked value", "fixture spelling broken")
    return spelled, source


def run_S4(w):
    named = {"RUNNER_CHECK_NAMED": "one"}
    w.describe(comparison=True)
    (w.repo / "input.txt").write_text("b")
    w.git("add", "input.txt")
    changed = w.commit("changed one tracked byte")
    common = ("--commit", w.head, "--old", w.head)
    base = w.request(*common, env=named).record()
    variants = [
        ("tracked byte", ("--commit", changed, "--old", w.head), (), named, None, None),
        ("suite byte", common, (), named, w.suite / "unchanged.txt", "b"),
        ("nested byte", common, (), named, w.nested / "nested.txt", "b"),
        ("argument and selection", common, ("--case", "other case"), named, None, None),
        ("named environment", common, (), {"RUNNER_CHECK_NAMED": "two"}, None, None),
        ("data changed with restored mtime", common, (), named, w.data, "b"),
        ("compiler version", common, (), named, w.tool, "compiler-probe-v2"),
        ("old version", ("--commit", w.head, "--old", changed), (), named, None, None),
    ]
    for label, options, args, env, file, new in variants:
        if file:
            before = file.read_bytes()
            attrs = file.stat()
            if file == w.tool:
                w.tool_version(new)
            else:
                file.write_text(new)
            if file == w.data:
                os.utime(file, ns=(attrs.st_atime_ns, attrs.st_mtime_ns))
        try:
            run = w.request(*options, args=args, env=env).record()
            need(run != base, f"{label} did not invalidate the key")
            need(w.request(*options, args=args, env=env).record(cached=True) == run,
                 f"{label} did not produce a reusable key")
        finally:
            if file:
                file.write_bytes(before)
        need(w.request(*common, env=named).record(cached=True) == base, f"{label} changed more than one input")


    cache = w.suite / "__pycache__"
    cache.mkdir()
    (cache / "ignored.pyc").write_text("fixture cache")
    (w.nested / "also-ignored.pyc").write_text("fixture cache")
    need(w.request(*common, env=named).record(cached=True) == base, "Python cache files affected the key")

    spelled, source = linked_suite(w)
    first = w.request(suite=spelled).record(verdict="no cases")
    need(gzip.decompress((first / "output.txt.gz").read_bytes()).decode().strip() == "first linked value",
         "suite argument through a link: the suite did not read the expected file")
    attrs = source.stat()
    source.write_text("other linked value")
    os.utime(source, ns=(attrs.st_atime_ns, attrs.st_mtime_ns))
    second = w.request(suite=spelled).record(verdict="no cases")
    need(second != first, "suite argument through a link: changing the data the suite reads was answered from the store")

    # Added later: a named path through a folder that does
    # not exist yet, followed by "..", cannot be opened; once the folder exists it can. A result
    # made while it was missing must not answer the request afterwards.
    (w.root / "through-hop.txt").write_text("reachable once hop exists")
    saved = (w.suite / "suite.toml").read_text()  # the cases after this one use it
    w.describe()
    description = (w.suite / "suite.toml").read_text()
    (w.suite / "suite.toml").write_text(description.replace(
        "data = " + json_line([str(w.data)]), "data = " + json_line([str(w.data), "../hop/../through-hop.txt"])))
    missing = w.request(args=("--case", "hop")).finish()
    (w.root / "hop").mkdir()
    present = w.request(args=("--case", "hop")).finish()
    need("runner: answered from " not in present.text,
         f"a result made while a named path could not be opened answered once it could: {present.text[-600:]}")
    # The same inside a named data folder: a link whose target passes a missing folder and "..".
    folder = w.root / "data-folder"
    folder.mkdir()
    (folder / "plain.txt").write_text("plain")
    (w.root / "beside-target.txt").write_text("reachable once gone exists")
    (folder / "hop-link").symlink_to("../gone/../beside-target.txt")
    w.describe()
    description = (w.suite / "suite.toml").read_text()
    (w.suite / "suite.toml").write_text(description.replace(
        "data = " + json_line([str(w.data)]), "data = " + json_line([str(w.data), str(folder)])))
    w.request(args=("--case", "folder-hop")).finish()
    for gone in ("gone", "gone-too"):  # each link in turn becomes openable
        if gone == "gone-too":  # a folder link added after the file link's case
            (w.root / "beside-folder").mkdir()
            (w.root / "beside-folder" / "inside.txt").write_text("reachable once gone-too exists")
            (folder / "hop-folder-link").symlink_to("../gone-too/../beside-folder")
            w.request(args=("--case", "folder-hop")).finish()
        (w.root / gone).mkdir()
        present = w.request(args=("--case", "folder-hop")).finish()
        need("runner: answered from " not in present.text,
             f"a link in a data folder that could not be opened answered once it could ({gone}): {present.text[-600:]}")
    # Added later: the system, not text, decides what a
    # spelling names. A suite argument through a missing folder and "..", and a named file
    # spelled with a trailing slash, cannot be opened: the request is refused, nothing starts,
    # and once the folder exists the suite runs.
    w.describe()
    before = len(w.events())
    through_absent = Path(str(w.root / "absent") + "/../" + w.suite.name)
    refused = w.request(suite=through_absent, args=("--case", "absent"))
    need(refused.code == 125 and len(w.events()) == before,
         f"a suite argument the system cannot open was run: {refused.text[-600:]}")
    (w.root / "absent").mkdir()
    ran = w.request(suite=through_absent, args=("--case", "absent")).record()
    need(len(w.events()) == before + 1 and ran, "the suite argument did not run once it could be opened")
    description = (w.suite / "suite.toml").read_text()
    (w.suite / "suite.toml").write_text(description.replace(
        "data = " + json_line([str(w.data)]), "data = " + json_line([str(w.data) + "/"])))
    slash = w.request(args=("--case", "trailing-slash"))
    need(slash.code == 125 and len(w.events()) == before + 1,
         f"a named file spelled with a trailing slash was run: {slash.text[-600:]}")
    # Added after verification 7: inside a named folder, a link to "missing/.." cannot be opened
    # (the system says it does not exist); it counts by its spelling and the suite runs.
    folder = w.root / "folder-with-unopenable-link"
    folder.mkdir()
    (folder / "plain.txt").write_text("plain")
    (folder / "up-link").symlink_to("missing/..")
    (w.suite / "suite.toml").write_text(description.replace(
        "data = " + json_line([str(w.data)]), "data = " + json_line([str(w.data), str(folder)])))
    unopenable = w.request(args=("--case", "unopenable-link"))
    need(unopenable.code == 0 and "runner: record " in unopenable.text,
         f"a folder holding a link the system cannot open was refused: {unopenable.text[-600:]}")
    (w.suite / "suite.toml").write_text(saved)

    # Added later: a named path with a link followed by ".."
    # names the file the system opens (the link's target's parent), not the one text
    # normalisation gives. Absolute data path and a relative nested path inside the suite.
    real = w.root / "real-place"
    (real / "inside").mkdir(parents=True)
    (real / "through-link.txt").write_text("real one")
    (w.root / "through-link.txt").write_text("decoy one")
    (w.root / "place-link").symlink_to(real / "inside", target_is_directory=True)
    (real / "nested-real").mkdir()
    (real / "nested-real" / "n.txt").write_text("real nested")
    (w.suite / "nested-link").symlink_to(real / "inside", target_is_directory=True)
    (w.suite / "nested-real").mkdir()
    (w.suite / "nested-real" / "n.txt").write_text("decoy nested")
    description = (w.suite / "suite.toml").read_text()
    spelled = str(w.root / "place-link/../through-link.txt")
    description = description.replace("data = " + json_line([str(w.data)]),
                                      "data = " + json_line([str(w.data), spelled]))
    description = description.replace("nested = " + json_line([str(w.nested)]),
                                      "nested = " + json_line([str(w.nested), "nested-link/../nested-real"]))
    need(spelled in description and "nested-link/../nested-real" in description, "fixture description not rewritten")
    (w.suite / "suite.toml").write_text(description)
    linked = w.request(*common, env=named).record()
    for label, file in (("decoy data", w.root / "through-link.txt"),
                        ("decoy nested", w.suite / "nested-real" / "n.txt")):
        file.write_text("decoy changed")
        # The suite folder's own bytes change with the decoy nested file; only the data decoy
        # must leave the key alone.
        if label == "decoy data":
            need(w.request(*common, env=named).record(cached=True) == linked,
                 "a file the named path does not reach changed the key")
    linked = w.request(*common, env=named).record()
    for label, file in (("data through a link", real / "through-link.txt"),
                        ("nested through a link", real / "nested-real" / "n.txt")):
        attrs = file.stat()
        file.write_text("changed in place")
        os.utime(file, ns=(attrs.st_atime_ns, attrs.st_mtime_ns))
        rerun = w.request(*common, env=named).record()
        need(rerun != linked, f"{label}: changing the file the system opens did not invalidate the key")
        linked = rerun


def run_S5(w):
    w.describe()
    first = {"RUNNER_CHECK_NAMED": "allowed-3", "RUNNER_CHECK_EXTRA": "deny-secret-9"}
    record = w.request(env=first).record()
    event = record_observation(record)
    need(event["named"] == "allowed-3" and event["extra"] is None and event["path"] and event["home"],
         "suite environment did not preserve the allowlist")
    need("deny-secret-9" not in (record / "record.json").read_text(), "unlisted variable reached metadata")
    need(w.request(env=first | {"RUNNER_CHECK_EXTRA": "different"}).record(cached=True) == record,
         "unlisted variable reached the key")


def run_S6(w):
    forecast = w.start("forecast", w.repo, w.suite).finish()
    need(forecast.code == 0 and "no description: always runs" in forecast.text, forecast.text)
    records = [w.request(args=w.command()).record(verdict="no cases") for _ in range(2)]
    need(records[0] != records[1] and len(w.events()) == 2, "undescribed suite was answered from store")
    need(all("fixture stdout:" in output(record) for record in records), "undescribed suite lost its output")
    again = w.start("forecast", w.repo, w.suite).finish()
    need(again.code == 0 and "no description: always runs" in again.text, again.text)


def run_S7(w):
    w.describe()
    alone = w.request("--commit", w.head).record()
    (w.repo / "input.txt").write_text("b")
    w.git("add", "input.txt")
    new = w.commit("comparison candidate")
    clean_source = snapshot(w.repo)
    w.describe(comparison=True)
    refused = w.request("--commit", new)
    need(refused.code == 125 and len(w.events()) == 1, "comparison without --old was started")
    pair = w.request("--commit", new, "--old", w.head).record()
    event = record_observation(pair)
    need(pair != alone and event["head"] == new and event["input"] == "b" and
         event["old"] == w.head + ":a" and event["old_checkout"] not in (event["checkout"], str(w.repo)) and
         not Path(event["old_checkout"]).exists(),
         "old program was not built in a distinct clean copy of the old revision")
    need(digest((w.head + ":a").encode()) in (pair / "record.json").read_text(), "old program hash missing")
    need(w.request("--commit", new, "--old", w.head).record(cached=True) == pair and
         snapshot(w.repo) == clean_source, "comparison is not reusable or touched the requested repo")


def wait_started(w, count):
    return await_condition(lambda: (events if len(events := w.events()) >= count else None),
                           f"suite did not start {count} time(s)")


def stopped(event):
    for pid in (event["pid"], event["child"]):
        if pid:
            await_condition(lambda: not alive(pid), f"runner left process {pid} running")


def interrupted(call):
    call.finish()
    need(call.code != 0 and "runner: record " not in call.text and
         "runner: answered from " not in call.text, f"interrupted run became a result: {call.text}")


def run_S8(w):
    # "parent" added later: whichever process of the runner
    # started the suite is killed; the suite and its child must stop and no record remain.
    for kind in ("timeout", "killed", "terminated", "parent"):
        original = set(w.records())
        temporary = set(w.tmp.iterdir())  # the run's clean copy lives under TMPDIR outside a worker
        if kind == "timeout":
            w.describe("--mode", "stall-first", timeout=2)
        elif kind == "killed":
            w.describe("--mode", "stall-first")
        else:  # a key of its own, so the record kept after an earlier kind does not answer it
            w.describe("--mode", "stall-first", "--case", kind)
        call = w.request(wait=False)
        event = wait_started(w, 1)[0]
        need(event["child"] and alive(event["child"]), f"{kind} fixture had no running child")
        if kind == "killed":
            os.kill(call.process.pid, signal.SIGKILL)
        if kind == "terminated":
            os.kill(call.process.pid, signal.SIGTERM)
        if kind == "parent":
            parent = int(Path(f"/proc/{event['pid']}/stat").read_text(errors="replace").rsplit(")", 1)[1].split()[1])
            os.kill(parent, signal.SIGKILL)
        interrupted(call)
        stopped(event)
        need(set(w.records()) == original, f"{kind} left a record")
        # Added later: whichever runner process survives
        # removes the run's clean copy.
        await_condition(lambda: set(w.tmp.iterdir()) == temporary or None,
                        f"{kind} left temporary files: {sorted(set(w.tmp.iterdir()) - temporary)}")
        w.request().record()
        need(len(w.events()) == 2, f"a request after {kind} did not rerun")
        for marker in w.observer.glob("run-*.json"):
            marker.unlink()


def run_S9(w):
    gate = w.root / "release-first"
    w.describe("--gate", str(gate))
    first = w.request(wait=False)
    wait_started(w, 1)
    waiter = w.request(wait=False)
    time.sleep(0.65)
    need(len(w.events()) == 1 and waiter.process.poll() is None and first.process.poll() is None,
         "second same-key request neither waited nor shared the first run")
    gate.touch()
    record = first.finish().record()
    need(waiter.finish().record(cached=True) == record and len(w.events()) == 1,
         "waiter did not answer from the first run")
    for marker in w.observer.glob("run-*.json"):
        marker.unlink()
    w.describe("--mode", "stall-first")
    first = w.request(wait=False)
    event = wait_started(w, 1)[0]
    waiter = w.request(wait=False)
    time.sleep(0.65)
    need(len(w.events()) == 1 and waiter.process.poll() is None, "waiter did not wait before death")
    os.kill(first.process.pid, signal.SIGKILL)
    interrupted(first)
    stopped(event)
    waiter.finish().record()
    need(len(w.events()) == 2 and len(w.records()) == 2, "waiter did not take over once")
    readme = (RUNNER.parent / "README.md").read_text().lower()
    need("worker" in readme and "store" in readme and re.search(
         r"(independent|separate|each|across|different|between)", readme),
         "README does not describe coordination scope between workers' stores")


def run_S10(w):
    w.describe()
    modes = (
        ("mixed", "passed", 3), ("failure", "failed", 7),
        ("uncertain", "unverified", 0), ("empty", "no cases", 0),
    )
    for mode, verdict, code in modes:
        args = ("--mode", mode, "--exit", str(code))
        record = w.request(args=args).record(verdict=verdict, code=code)
        repeat = w.request(args=args)
        need(repeat.record(cached=True, verdict=verdict, code=code) == record, "cached verdict changed")
        if verdict != "passed":
            need("fixture stdout: unique stream marker" in repeat.text and
                 str(record / "output.txt.gz") in repeat.text, "kept non-pass lacks output or its path")
    args = ("--mode", "failure", "--exit", "7")
    older = w.request(args=args).record(cached=True, verdict="failed", code=7)
    before = snapshot(older)
    reason = "repeat because the input fixture needs a second observation"
    newer = w.request("--fresh", reason, args=args).record(verdict="failed", code=7)
    need(older != newer and snapshot(older) == before and reason in (newer / "record.json").read_text(),
         "fresh did not retain both immutable records with its reason")


def run_S11(w):
    w.describe()
    record = w.request(args=("--mode", "links")).record()
    event = record_observation(record)
    for part in ("checkout", "evidence", "tmp"):
        need(not Path(event[part]).exists(), f"{part} was left behind")
    record_before = snapshot(record)
    # Make all fixture sources unavailable and verify the record alone still has the bytes.
    for source in (w.suite, w.nested, w.repo):
        source.rename(source.with_name(source.name + "-away"))
    for path in record.rglob("*"):
        if path.is_symlink():
            need(is_within(path, record) and path.exists(), f"record contains outside link: {path}")
    need(record_before == snapshot(record) and bool(load_results(record / "files")["rows"]) and
         "fixture stderr:" in output(record) and
         (record / "files/kept/small.txt").read_text() == "retained fixture", "record not self-contained")


def run_S12(w):
    w.describe()
    shared = w.request().record()
    files_before = snapshot(w.store)
    for worker_id, has_evidence in (("worker-fixture-one", True), ("worker-fixture-two", False)):
        parent = w.root / worker_id
        temp, evidence = parent / "tmp", parent / "evidence"
        temp.mkdir(parents=True)
        (parent / ".am-session").touch()
        if has_evidence:
            evidence.mkdir()
        destination = (evidence if has_evidence else temp) / "check-records"
        env = {"TMPDIR": str(temp)}
        need(w.request(env=env).record(cached=True) == shared, "worker could not read shared store")
        args = ("--case", worker_id)
        local = w.request(args=args, env=env).record()
        event = record_observation(local)
        need(is_within(local, destination) and is_within(Path(event["checkout"]), temp) and
             f"made by worker {worker_id}" in (local / "record.json").read_text(), "wrong worker write scope or maker")
        need(w.request(args=args, env=env).record(cached=True) == local, "worker could not read local store")
        public_read = w.request(args=args, env={"CHECK_RUNNER_STORE": str(destination)})
        need(public_read.record(cached=True) == local, "worker store does not have shared-store layout")
        need(snapshot(w.store) == files_before, "worker wrote to shared store")
    (w.repo / "input.txt").write_text("dirty")
    env = {"TMPDIR": str(w.root / "worker-fixture-one/tmp")}
    for staged in (False, True):
        if staged:
            w.git("add", "input.txt")
        before = len(w.events())
        refusal = w.request(env=env)
        need(refusal.code == 125 and len(w.events()) == before and
             re.search(r"commit\b.*\bclone\b", refusal.text, re.I | re.S), "edited checkout was not refused as specified")


def run_S13(w):
    hidden = w.root / "hidden"
    hidden.mkdir()
    private = w.root / "hidden-store"
    private.mkdir()
    hidden_list = w.root / "hidden-list"
    hidden_list.write_text(str(hidden) + "\n")
    refused = w.root / "refused-scoring-suite"
    refused.mkdir()
    aliased = w.root / "refused-link"
    aliased.symlink_to(refused, target_is_directory=True)
    policy = (
        f"hidden_folders_file = {json_line(str(hidden_list))}\n"
        f"hidden_store = {json_line(str(private))}\n"
        f"[[refuse]]\npath = {json_line(str(refused))}\nreason = \"reserved scoring check\"\n"
    )
    (w.store / "config.toml").write_text(policy)
    for spelling in (refused, aliased):
        rejection = w.request(suite=spelling, args=w.command())
        need(rejection.code == 125 and "reserved scoring check" in rejection.text,
             "configured scoring path was not refused through both spellings")
    # Refusal by file name ([[refuse]] name).
    (w.store / "config.toml").write_text(
        policy + "[[refuse]]\nname = \"reserved_score.sh\"\nreason = \"reserved scoring script\"\n")
    for words in (("sh", "{checkout}/tools/reserved_score.sh"), ("reserved_score.sh",)):
        before = len(w.events())
        rejection = w.request(args=words)
        need(rejection.code == 125 and "reserved scoring script" in rejection.text and len(w.events()) == before,
             f"command naming a refused file was not refused: {words}")
    (w.store / "config.toml").write_text(policy)
    w.describe("--mode", "failure")
    for label, original in (("suite", w.suite), ("nested", w.nested), ("data", w.data)):
        victim = hidden / original.name
        original.rename(victim)
        original.symlink_to(victim, target_is_directory=victim.is_dir())
        try:
            record = w.request(args=("--case", label)).record(verdict="failed")
            need(is_within(record, private), f"hidden {label} was not routed to private store")
            forecast = w.start("forecast", w.repo, f"{w.suite}::--case {label}").finish()
            need(forecast.code == 0 and re.search(r"\b(?:exists|kept)\b", forecast.text, re.I) and
                 not any(value in forecast.text.lower() for value in
                         (str(record).lower(), str(private).lower(), "fixture stdout", "failed", "unverified")),
                 f"open forecast exposed private details for {label}: {forecast.text}")
            structured = require_json(w.start("forecast", "--json", w.repo, f"{w.suite}::--case {label}").finish())
            disclosure = json.dumps(structured).lower()
            need(not any(value in disclosure for value in (str(record).lower(), str(private).lower(),
                                                            '"failed"', '"unverified"')),
                 f"structured open forecast exposed private details for {label}")
        finally:
            original.unlink()
            victim.rename(original)
    # Added later: a data path reaching the hidden folder
    # through a link followed by ".." is hidden; the open store holds nothing of its run.
    (hidden / "inside").mkdir()
    (hidden / "secret.txt").write_text("synthetic hidden value")
    (w.root / "secret.txt").write_text("public decoy")  # what text normalisation would name
    (w.root / "hidden-link").symlink_to(hidden / "inside", target_is_directory=True)
    spelled = str(w.root / "hidden-link/../secret.txt")
    description = (w.suite / "suite.toml").read_text()
    (w.suite / "suite.toml").write_text(description.replace(
        "data = " + json_line([str(w.data)]), "data = " + json_line([str(w.data), spelled])))
    open_before = set(w.records())
    record = w.request(args=("--case", "through-link")).record(verdict="failed")
    need(is_within(record, private) and set(w.records()) == open_before,
         "data reached through a link and '..' into a hidden folder was recorded in the open store")
    (w.suite / "suite.toml").write_text(description)
    spelled, source = linked_suite(w)
    secret = hidden / "linked-secret"
    secret.write_text("synthetic hidden linked value")
    source.unlink()
    source.symlink_to(secret)
    open_before = set(w.records())
    record = w.request(suite=spelled).record(verdict="no cases")
    need(is_within(record, private) and set(w.records()) == open_before and
         "synthetic hidden linked value" not in "".join(
             gzip.decompress(p.read_bytes()).decode(errors="replace") for p in w.store.rglob("output.txt.gz")),
         "suite argument and data through links into a hidden folder: output reached the open store")
    hidden_list.unlink()
    record = w.request(args=("--case", "fail-closed")).record(verdict="failed")
    need(is_within(record, private) and not w.records() and
         not list(w.store.rglob("output.txt.gz")) and not list(w.store.rglob("results.json")) and
         not list(w.store.rglob("small.txt")), "unreadable policy or hidden output leaked into open store")


def require_json(call):
    need(call.code == 0, f"structured request failed: {call.text}")
    value = json.loads(call.text)
    need(isinstance(value, (dict, list)), "structured request did not return a JSON object or array")
    return value


def run_S14(w):
    w.describe()
    second = w.root / "suite-to-run"
    shutil.copytree(w.suite, second)
    delay = w.root / "forecast-delay"
    form = ("--case", "history case", "--delay-file", str(delay))
    for seconds in ("0.01", "0.74", "1.85", "3.02"):
        delay.write_text(seconds)
        w.request("--fresh", "sample for duration forecast", suite=second, args=form).record()
    w.request(suite=second, args=("--case", "unrelated form", "--sleep", "0.01")).record()
    # A nonidentical tree gives a cold request while preserving the suite and invocation form.
    (w.repo / "input.txt").write_text("b")
    w.git("add", "input.txt")
    new = w.commit("new nonidentical tree for forecast")
    kept = w.request("--commit", new, args=("--case", "case with spaces")).record()
    argv = (w.repo, "--commit", new,
            f"{w.suite}::--case 'case with spaces'",
            f"{second}::--case 'history case' --delay-file {shlex.quote(str(delay))}")
    count = len(w.events())
    forecast = w.start("forecast", *argv).finish()
    need(forecast.code == 0 and re.search(r"\bkept\b", forecast.text, re.I) and
         re.search(r"\bto run\b", forecast.text, re.I) and
         re.search(r"\bestimat", forecast.text, re.I) and re.search(r"\btotal\b", forecast.text, re.I) and
         re.search(r"\bload\b", forecast.text, re.I) and getpass.getuser() in forecast.text and
         "passed" in forecast.text and re.search(r"\d{4}-\d\d-\d\d", forecast.text),
         f"forecast lacks kept details, durations/load estimate or total: {forecast.text}")
    need(kept.is_dir() and len(w.events()) == count, "forecast started a suite")
    structured = require_json(w.start("forecast", "--json", *argv).finish())
    rendered = json.dumps(structured)
    need(w.suite.name in rendered and second.name in rendered, "structured forecast omits one requested suite")


def run_S15(w):
    w.describe("--sleep", "0.24", "--nested-command", str(w.nested / "nested.sh"))
    gate = w.root / "report-gate"
    args = ("--gate", str(gate))
    first = w.request(args=args, wait=False)
    wait_started(w, 1)
    waiter = w.request(args=args, wait=False)
    time.sleep(0.65)
    gate.touch()
    record = first.finish().record()
    need(output(record).count("nested fixture ran once") == 1, "nested fixture did not execute exactly once")
    waiter.finish().record(cached=True)
    w.request(args=args).record(cached=True)
    since = (datetime.now(timezone.utc) - timedelta(minutes=5)).isoformat()
    until = (datetime.now(timezone.utc) + timedelta(minutes=5)).isoformat()
    response = w.start("report", "--since", since, "--until", until).finish()
    body = response.text
    for label, pattern in (
        ("suite", re.escape(w.suite.name)), ("maker", re.escape(getpass.getuser())),
        ("run time", r"(?i)\b(?:ran|run|spent)\b"), ("waiting time", r"(?i)\bwait\w*"),
        ("avoided time estimate", r"(?i)\bestimat\w*"), ("size on disk", r"(?i)\b(?:bytes|disk|size)\b"),
        ("scope caveat", r"(?im)^.*(?:(?:without|outside).*runner|runner.*(?:direct|unseen|not seen)).*$"),
    ):
        need(response.code == 0 and re.search(pattern, body), f"report omits {label}: {body}")
    in_period = require_json(w.start("report", "--json", "--since", since, "--until", until).finish())
    future = (datetime.now(timezone.utc) + timedelta(days=1)).isoformat()
    later = (datetime.now(timezone.utc) + timedelta(days=2)).isoformat()
    outside = require_json(w.start("report", "--json", "--since", future, "--until", later).finish())
    need(w.suite.name in json.dumps(in_period) and w.suite.name not in json.dumps(outside), "report did not restrict its outcome to the report window")


def run_S16(w):
    w.describe()
    record = w.request().record()
    before = snapshot(record)
    need(w.request().record(cached=True) == record and snapshot(record) == before, "reuse rewrote record")
    for damage in ("bad JSON", "missing output"):
        if damage == "bad JSON":
            (record / "record.json").write_text("{")
        else:
            (record / "output.txt.gz").unlink()
        damaged = record
        rerun = w.request()
        record = rerun.record()
        need(record != damaged and re.search(r"\bwarn(?:ing)?\b", rerun.text, re.I),
             f"{damage} was not ignored with a warning")
    gate = w.root / "record-failure-gate"
    w.describe("--gate", str(gate), "--exit", "29")
    existing = set(w.records())
    call = w.request(wait=False)
    wait_started(w, 4)
    # Change only the isolated store, after the suite has started.
    moved = w.root / "renamed-store"
    w.store.rename(moved)
    w.store.write_text("publication path is a file")
    try:
        gate.touch()
        call.finish()
        need(call.code == 29 and "runner: record " not in call.text,
             f"failed publication masked the suite status: {call.code}\n{call.text}")
    finally:
        w.store.unlink()
        moved.rename(w.store)
    need(set(w.records()) == existing, "failed publication exposed a result")


def run_S17(w):
    w.describe("--mode", "oversize", limit=4096)
    record = w.request().record()
    files = record / "files"
    actual = {str(path.relative_to(files)) for path in files.rglob("*") if path.is_file() or path.is_symlink()}
    need(actual == {"results.json", "kept/small.txt"}, f"wrong set of retained files: {actual}")
    need("fixture stderr:" in output(record), "compressed stream is not readable")
    fields = list(atom(metadata(record)))
    raw = (record / "record.json").read_text()
    need("kept/large.bin" in raw and (8192 in fields or "8192" in fields) and digest(b"Z" * 8192) in fields,
         "omitted file does not have path, size and SHA-256")


def run_S18(w):
    w.describe("--mode", "mixed")
    record = w.request().record()
    values = list(atom(metadata(record)))
    wanted = [9.876, 4.567, 1.234]
    recognized = [float(n) for n in values if str(n) in tuple(str(item) for item in wanted)]
    need(any(recognized[i:i + 3] == wanted for i in range(len(recognized))),
         f"record does not summarize seconds longest first: {recognized}")
    raw = (record / "record.json").read_text()
    for label in ("long", "medium", "short"):
        need(label in raw, f"record summary does not name {label}")


def run_P1(w):
    repo = snapshot(w.repo)
    direct_before = w.direct()
    after_direct = snapshot(w.repo)
    # The suite's ordinary build output is allowed during direct invocation.
    need({k: v for k, v in after_direct.items() if k.split("/")[0] not in ("target", "build-output")} == repo,
         "direct fixture changed tracked files or Git metadata")
    if not RUNNER.is_file():
        return "pass: direct suite; runner-side immutability unverified (runner absent)"
    w.describe()
    suite = snapshot(w.suite)
    nested = snapshot(w.nested)
    w.request().record()
    need(snapshot(w.repo) == after_direct and snapshot(w.suite) == suite and snapshot(w.nested) == nested,
         "runner changed the source checkout, its Git data or an original suite folder")
    shutil.rmtree(w.root / "direct-evidence")
    need(w.direct()["rows"] == direct_before["rows"], "direct command changed its results after a runner request")
    return "pass"


def run_P4(w):
    # This is the runner-only part. The external check observes real fast-check integration.
    w.describe()
    record = w.request().record()
    need(w.request().record(cached=True) == record, "standalone checks did not exercise runner")
    missing = w.start("report", env={"CHECK_RUNNER_STORE": str(w.root / "missing")}).finish()
    need(missing.code == 125 and bool(missing.text.strip()), "missing store did not refuse with a message")


def main():
    started = time.monotonic()
    print(f"Runner checks starting at load {os.getloadavg()[0]:.2f}", flush=True)
    stage_two = runpy.run_path(str(HERE / "stage2.py"), init_globals={"harness": sys.modules[__name__]})
    checks = [*(f"S{i}" for i in DELIVER), "P1", "P4"]
    checks = {check_id: globals()[f"run_{check_id}"] for check_id in checks}
    checks.update({check_id: stage_two[check_id] for check_id in (
        *(f"S{i}" for i in range(19, 27)), "HiddenRead", "S19_own_lookups",
    )})
    failed = False
    for check_id, check in checks.items():
        start = time.monotonic()
        try:
            with world() as w:
                if check_id != "P1" and not RUNNER.is_file():
                    missing = w.request()
                    need(missing.code != 0 and "can't open file" in missing.text and
                         "No such file" in missing.text, f"unexpected missing-runner result: {missing.text}")
                    raise AssertionError("runner.py absent; CLI cannot open the entry point")
                outcome = check(w) or "pass"
        except Exception as error:
            failed = True
            outcome = "fail: " + " ".join(str(error).splitlines())
            if not isinstance(error, AssertionError):
                outcome += f" ({type(error).__name__})"
        print(f"{check_id} {outcome} [{time.monotonic() - start:.2f}s]", flush=True)
    elapsed = time.monotonic() - started
    print(f"Runner checks took {elapsed:.2f}s; load {os.getloadavg()[0]:.2f}", flush=True)
    return int(failed)


if __name__ == "__main__":
    sys.exit(main())
