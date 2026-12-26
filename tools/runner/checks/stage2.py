"""Stage 2 scenarios. Loaded by run.py with the shared CLI harness."""

from contextlib import contextmanager
import ctypes
import json
import math
import os
from pathlib import Path
import pwd
import re
import shlex
import shutil

need = harness.need
metadata = harness.metadata
observation = harness.record_observation
snapshot = harness.snapshot
within = harness.is_within
PYTHON = harness.PYTHON
HERE = harness.HERE
FIXED = ("PATH", "LANG", "LC_ALL", "LC_CTYPE", "TZ", "HOME", "USER", "LOGNAME")
NAMED = "RUNNER_CHECK_NAMED"
FORM_ONLY = "RUNNER_CHECK_FIXED"


def describe(w, forms=None, default=None, *, data=False, probe=None, build=None, exact=False):
    fixture = w.suite / "forms_fixture.py"
    shutil.copyfile(HERE / fixture.name, fixture)
    command = [PYTHON, "-I", "-X", "utf8", "-B", "{suite}/forms_fixture.py",
               "suite", "{evidence}", "{checkout}", str(w.observer)]
    lines = [
        "command = " + json.dumps(command),
        'results = "results.json"',
        'cases = "/rows"',
        f'env = ["{NAMED}"]',
    ]
    if exact:
        lines.append("commit_id = true")
    if data:
        lines.append("data = " + json.dumps([str(w.data)]))
    if probe:
        lines.append("tools = " + json.dumps([shlex.join(
            [PYTHON, "-I", "-X", "utf8", "-B", str(fixture), "probe", str(probe)])]))
    if default is not None:
        lines.append("default_form = " + json.dumps(default))
    if build:
        lines += ["[comparison]", "build = " + json.dumps(
            [PYTHON, "-I", "-X", "utf8", "-B", str(fixture), "build", str(build)])]
    for name, (args, env, repeatable) in (forms or {}).items():
        lines += [f"[forms.{name}]", "args = " + json.dumps(args),
                  "env = { " + ", ".join(f"{key} = {json.dumps(value)}" for key, value in env.items()) + " }"]
        if repeatable is not None:
            lines.append(f"repeatable = {str(repeatable).lower()}")
    path = w.suite / "suite.toml"
    path.write_text("\n".join(lines) + "\n")
    return path


def worker(w, name):
    session = w.root / name
    (session / "tmp").mkdir(parents=True)
    (session / "evidence").mkdir()
    (session / ".am-session").touch()
    return {"TMPDIR": str(session / "tmp")}, session / "evidence/check-records"


def change_tree(w):
    (w.repo / "input.txt").write_text("b")
    w.git("add", "input.txt")
    return w.commit("change tracked input")


def forecast(w, *options, selection=None, env=None, structured=False):
    call = w.start("forecast", w.repo, *options, *(("--json",) if structured else ()),
                   selection or w.suite, env=env).finish()
    need(call.code == 0, f"forecast exited {call.code}: {call.text.strip()}")
    return harness.require_json(call) if structured else call.text


def line_has(text, *parts):
    return any(all(re.search(pattern, line, re.I) for pattern in parts) for line in text.splitlines())


def named(name):
    return rf"(?<![\w-]){re.escape(name)}(?![\w-])"


def marked(path, form, own):
    record = metadata(path)
    need("form" in record and record["form"] == form and record.get("own_arguments") is own,
         f"record does not name form={form!r} and own_arguments={own}")


def answer(call, record, form):
    need(call.record(cached=True) == record, "answer used a different record")
    need(any(line.startswith("runner: ") and re.search(named(form), line) for line in call.text.splitlines()[:-1]),
         f"answer does not name {form}")


def stage2_row(rows, form):
    matches = [row for row in rows if "form" in row and row["form"] == form]
    need(len(matches) == 1, f"expected one row for form {form!r}, got {len(matches)}")
    return matches[0]


def policy(w):
    hidden = w.root / "hidden"
    hidden.mkdir()
    private = w.root / "private-store"
    private.mkdir()
    listing = w.root / "hidden-list"
    listing.write_text(str(hidden) + "\n")
    (w.store / "config.toml").write_text(
        f"hidden_folders_file = {json.dumps(str(listing))}\n"
        f"hidden_store = {json.dumps(str(private))}\n")
    return hidden, private, listing


def S19(w):
    probe, build = w.root / "probe-observations", w.root / "build-observations"
    describe(w, probe=probe, build=build)
    configured = {"PATH": os.defpath, "LANG": "C", "LC_ALL": "C", "LC_CTYPE": "C",
                  "TZ": "UTC0"}
    account = pwd.getpwuid(os.getuid())
    expected = configured | dict(HOME=account.pw_dir, USER=account.pw_name, LOGNAME=account.pw_name)
    config = w.store / "config.toml"
    config.write_text("[environment]\n" + "\n".join(
        f"{k} = {json.dumps(v)}" for k, v in configured.items()) + "\n")
    locales = ("C.UTF-8", "C.utf8", "POSIX", "C")
    callers = []
    for i, lang in enumerate(locales):
        home = w.root / f"caller-home-{i}"
        home.mkdir()
        callers.append(dict(PATH=f"{w.root}/search-{i}:{os.defpath}", LANG=lang, LC_ALL=lang,
                            LC_CTYPE=lang, TZ=f"GMT+{i}", HOME=str(home),
                            USER=f"caller-user-{i}", LOGNAME=f"caller-login-{i}"))
    callers[2] |= worker(w, "builder-fixture")[0]
    callers[3] |= worker(w, "verifier-fixture")[0]
    first = w.request("--old", w.head, env=callers[0]).record()
    answers = [w.request("--old", w.head, env=env) for env in callers[1:]]
    seen = observation(first)["env"]
    transcript = [json.loads(line) for path in (probe, build) for line in path.read_text().splitlines()]
    problems = []
    if {key: seen[key] for key in FIXED} != expected:
        wrong = [key for key in FIXED if seen[key] != expected[key]]
        problems.append("suite used caller settings for " + ", ".join(wrong))
    if any({key: row[key] for key in FIXED} != expected for row in transcript):
        problems.append("tool probe or comparison build used caller settings")
    if len(w.events()) != 1 or any(f"runner: answered from {first}" not in call.text for call in answers):
        problems.append("changed caller settings did not reuse the outside key")
    need(not problems, "; ".join(problems))

    # A present table can omit a name. Python's UTF-8 mode avoids locale coercion
    # by the observing fixture when LC_CTYPE is absent.
    config.write_text('[environment]\nPATH = ' + json.dumps(os.defpath) + '\n')
    pruned = w.request("--old", w.head, env=callers[0]).record()
    more = observation(pruned)["env"]
    need(pruned != first and all(more[key] is None for key in ("LANG", "LC_ALL", "LC_CTYPE", "TZ")),
         "omitted settings were forwarded or did not affect the key")


def S20(w):
    describe(w, {
        "garden": (["first word", "--case={suite}/leaf"], {NAMED: "green", FORM_ONLY: "fixed"}, True),
        "orchard": (["other word"], {NAMED: "red"}, True),
    }, "garden")
    first = w.request(env={NAMED: "caller-green", FORM_ONLY: "caller-fixed", "RUNNER_CHECK_EXTRA": "deny"}).record()
    again = w.request(env={NAMED: "other-caller", FORM_ONLY: "other-fixed"})
    seen = observation(first)
    issues = []
    if seen["words"] != ["first word", f"--case={w.suite}/leaf"]:
        issues.append(f"default form arguments were not applied (suite saw {seen['words']})")
    if (seen["env"][NAMED], seen["env"][FORM_ONLY], seen["env"]["RUNNER_CHECK_EXTRA"]) != ("green", "fixed", None):
        issues.append("form-fixed environment was not applied")
    if f"runner: answered from {first}" not in again.text:
        issues.append("changing form-fixed caller values changed the key")
    need(not issues, "; ".join(issues))
    explicit = w.request("--form", "garden", env={NAMED: "a third caller"})
    answer(explicit, first, "garden")
    other = w.request("--form", "orchard", env={NAMED: "caller-red"}).record()
    seen = observation(other)
    need(seen["words"] == ["other word"] and seen["env"][NAMED] == "red" and seen["env"][FORM_ONLY] is None,
         "explicit form did not select exactly its arguments and environment")


def S21(w):
    describe(w, {
        "plain": ([], {}, True), "sprig": (["--tag", "sprig"], {}, True),
        "twin": (["--tag", "sprig"], {}, True),
    }, "plain")
    own = w.request(args=("--tag", "sprig")).record()
    second = w.request(args=("--tag", "sprig"))
    need(f"runner: answered from {own}" not in second.text,
         "record made with own arguments answered an identical request")
    second.record()
    sprig = w.request("--form", "sprig").record()
    twin = w.request("--form", "twin").record()
    need(len({own, sprig, twin}) == 3 and observation(own)["words"] == observation(sprig)["words"] ==
         observation(twin)["words"], "equivalent arguments or another name answered the request")
    answer(w.request("--form", "sprig"), sprig, "sprig")
    answer(w.request("--form", "twin"), twin, "twin")
    plain = w.request().record()
    answer(w.request(), plain, "plain")
    older = snapshot(plain)
    fresh = w.request("--fresh", "separate observation").record()
    need(fresh != plain and snapshot(plain) == older, "--fresh did not keep both records")
    answer(w.request(), fresh, "plain")

    # Lift the S4 inputs into a repeatable form. Own arguments are exercised above.
    w.describe(comparison=True)
    desc = w.suite / "suite.toml"
    spec = 'default_form = "sprig"\n' + desc.read_text() + '\n[forms.sprig]\nrepeatable = true\n'
    desc.write_text(spec)
    common = ("--commit", w.head, "--old", w.head)
    baseline_env = {NAMED: "one"}
    base = w.request(*common, env=baseline_env).record()
    changed = change_tree(w)
    for label, options, env in (
        ("new tree", ("--commit", changed, "--old", w.head), baseline_env),
        ("old tree", ("--commit", w.head, "--old", changed), baseline_env),
        ("forwarded variable", common, {NAMED: "two"}),
    ):
        run = w.request(*options, env=env).record()
        need(run != base, f"changed {label} reused the old record")
        answer(w.request(*options, env=env), run, "sprig")
    for path, content in (
        (w.suite / "unchanged.txt", "changed suite"), (w.nested / "nested.txt", "changed nested suite"),
        (w.data, "changed data"), (w.tool, "#!/bin/sh\nprintf 'other version\\n'\n"),
        (desc, spec + "# description changed without changing effective command\n"),
    ):
        before, stamp = path.read_bytes(), path.stat()
        path.write_text(content)
        if path == w.data:
            os.utime(path, ns=(stamp.st_atime_ns, stamp.st_mtime_ns))
        try:
            run = w.request(*common, env=baseline_env).record()
            need(run != base, f"changed {path.name} reused the old record")
            answer(w.request(*common, env=baseline_env), run, "sprig")
        finally:
            path.write_bytes(before)
    answer(w.request(*common, env=baseline_env), base, "sprig")


def S22(w):
    describe(w, {"metered": (["--measure=load"], {}, None),
                 "explicit_false": (["--measure=load"], {}, False)}, "metered")
    first = w.request().record()
    again = w.request()
    need(f"runner: answered from {first}" not in again.text, "an unmarked default form was answered")
    second = again.record()
    need(first != second and "measurement" in observation(second), "unmarked requests did not both run")
    for default in (True, False):
        if not default:
            for _ in range(2):
                marked(w.request("--form", "explicit_false").record(), "explicit_false", False)
        name = "metered" if default else "explicit_false"
        # No --form needed to see whether forecast labels and estimates both histories.
        predicted = forecast(w)
        need(line_has(predicted, named(name), r"\balways runs\b"), f"forecast omitted always runs for {name}")
        row = stage2_row(forecast(w, structured=True)["suites"], name)
        need(row["estimate_seconds"] > 0 and len(row["samples"]) == 2, f"runs for {name} did not enter its forecast")
        group = stage2_row(harness.require_json(w.start("report", "--json").finish())["groups"], name)
        need(group["seconds_run"] > 0 and group["answers"] == [], f"report counted a run of {name} as an answer")


def S23(w):
    describe(w, {"sprig": (["form-argument"], {}, True)}, "sprig")
    args = ("--case", "own words")
    first = w.request(args=args).record()
    again = w.request(args=args)
    need(f"runner: answered from {first}" not in again.text, "repeat of own arguments was answered")
    records = [first, again.record(), w.request("--form", "sprig", args=args).record(),
               w.request("--form", "sprig", args=args).record()]
    for record in records:
        marked(record, "sprig", True)
        need(observation(record)["words"] == ["form-argument", *args], "own arguments were not appended in order")
    need(len(set(records)) == len(w.events()) == 4, "own requests did not each run and record")
    for options in ((), ("--form", "sprig")):
        selection = f"{w.suite}::{shlex.join(args)}"
        predicted = forecast(w, *options, selection=selection)
        need("own arguments: always runs" in predicted, "forecast omitted own arguments: always runs")
        structured = forecast(w, *options, selection=selection, structured=True)
        if options:
            rows = structured["suites"]
            named_rows = [row for row in rows if row.get("form") == "sprig"]
            need(named_rows and all(row.get("own_arguments") is True for row in named_rows),
                 "named own-arguments forecast lost its marker")
    plain = w.request().record()
    answer(w.request(), plain, "sprig")


def S24(w):
    probe = w.root / "tool-observations"
    distinct = {"iris": (["iris"], {}, True), "aster": (["aster"], {}, True)}
    problems = []

    def refuse(label, names, *args):
        reads = probe.read_bytes() if probe.exists() else b""
        before = len(w.events())
        call = w.request(*args)
        if call.code != 125 or len(w.events()) != before:
            problems.append(f"{label} ran or failed to refuse (exit {call.code})")
        elif not all(re.search(named(name), call.text) for name in names):
            suffix = " (CLI does not support --form)" if "--form" in args and "unrecognized arguments" in call.text else ""
            problems.append(f"{label} did not list {', '.join(names)}{suffix}")
        if (probe.read_bytes() if probe.exists() else b"") != reads:
            problems.append(f"{label} started a tool probe")

    describe(w, distinct, probe=probe)
    refuse("missing default", distinct)
    refuse("unknown selection", distinct, "--form", "missing-form")
    describe(w, {"iris": (["same"], {}, True), "aster": (["same"], {}, False)}, "iris", probe=probe)
    refuse("conflicting repeatability", distinct)
    describe(w, probe=probe)
    refuse("form on a description without forms", (), "--form", "iris")
    need(not problems, "; ".join(problems))


def S25(w):
    _, _, listing = policy(w)
    branch = w.root / "already-described"
    describe(w)
    shutil.copytree(w.suite, branch)
    no_form = w.request(suite=branch).record()
    no_form_answer = w.request(suite=branch)
    need(no_form_answer.record(cached=True) == no_form, "no-form answer did not retain stage 1 behavior")
    describe(w, {"sprig": (["short"], {}, True), "metered": (["--measure=load"], {}, False),
                 "unrun": (["other"], {}, True)}, "sprig")
    first = w.request().record()
    second = w.request()
    need(second.record(cached=True) == first, "repeatable default was not answered")
    body = forecast(w)
    no_forms = forecast(w, selection=branch)
    raw = forecast(w, structured=True)["suites"]
    problems = []
    for name, state in (("sprig", "kept"), ("metered", "always runs"), ("unrun", "to run")):
        if not line_has(body, named(name), re.escape(state)):
            problems.append(f"forecast did not show {name} as {state}")
    if not all(any(row.get("form") == name and row.get("own_arguments") is False for row in raw)
               for name in ("sprig", "metered", "unrun")):
        problems.append("forecast JSON omitted form names or own-arguments markers")
    if "no forms stated" not in no_forms:
        problems.append("described suite without forms was not identified")
    if metadata(first).get("form") != "sprig" or metadata(first).get("own_arguments") is not False:
        problems.append("record omitted the form name or own-arguments marker")
    if not line_has(body, named("sprig"), r"kept", r"passed", r"outside a worker", r"\d{4}-\d\d-\d\d"):
        problems.append("kept named form lost verdict, maker or date")
    need(not problems, "; ".join(problems))
    answer(second, first, "sprig")
    marked(no_form, None, False)
    marked(w.request("--form", "metered").record(), "metered", False)
    source = harness.require_json(w.start("report", "--json").finish())
    text = w.start("report").finish()
    need(text.code == 0 and all(line_has(text.text, named(name), re.escape(str(w.suite)))
                                for name in ("sprig", "metered")), "text report omitted suite and form attribution")
    rows = source["groups"]
    for name, suite, count in (("sprig", w.suite, 1), ("metered", w.suite, 0), (None, branch, 1)):
        row = stage2_row([row for row in rows if row["suite"] == str(suite)], name)
        need(row["seconds_run"] > 0 and len(row["answers"]) == count, f"incorrect report accounting for {name}")
        need(math.isclose(sum(entry["kept_seconds"] for entry in row["answers"]),
                          row["estimate_seconds_not_spent"]), f"incorrect avoided time for {name}")

    # The hidden forecast must reveal no form names, private path or kept verdict.
    listing.write_text(str(w.suite) + "\n")
    private = w.request("--fresh", "private fixture").record()
    hidden_text = forecast(w)
    hidden_json = forecast(w, structured=True)["suites"]
    disclosure = hidden_text + json.dumps(hidden_json)
    need(len(hidden_json) == 1 and line_has(hidden_text, r"\b(?:kept|exists)\b") and
         not any(re.search(named(word), disclosure) for word in (
            "sprig", "metered", "unrun", "passed", "outside a worker", str(w.suite), str(private))),
         "hidden forecast exposed form, path, maker or verdict details")


def S26(w):
    hidden, private, _ = policy(w)
    (hidden / "branch").mkdir()
    (hidden / "leaf").write_text("private input")
    (w.root / "leaf").write_text("public decoy")
    (w.root / "route").symlink_to(hidden / "branch", target_is_directory=True)
    relative = "../route/../leaf"
    missing = "../absent/../route/../leaf"
    describe(w)
    control = w.request(args=(f"--path={missing}",)).record()
    need(within(control, w.store), "argument the system cannot open was treated as a hidden path")
    problems = []
    for label, args in (("caller word", (relative,)), ("caller equals", (f"--path={relative}",)),
                        ("caller placeholder", (f"--path={{suite}}/{relative}",)),
                        ("default form word", ()), ("default form option", ())):
        if label.startswith("default"):
            words = (["{suite}/" + relative] if label.endswith("word") else [f"--path={{suite}}/{relative}"])
            describe(w, {"sprig": (words, {}, False)}, "sprig")
        before = snapshot(w.store)
        result = w.request(args=args).record()
        if not within(result, private) or snapshot(w.store) != before:
            problems.append(f"{label} published files to the open store")
        if not (result / "files/results.json").is_file() or "leaf" not in harness.output(result):
            problems.append(f"{label} did not retain the resolved argument in private evidence")
    need(not problems, "; ".join(problems))


@contextmanager
def access_watch(path):
    # IN_ACCESS observes reads without perturbing the data file's hash identity.
    libc = ctypes.CDLL(None, use_errno=True)
    fd = libc.inotify_init1(os.O_NONBLOCK | os.O_CLOEXEC)
    if fd < 0:
        raise OSError(ctypes.get_errno(), "inotify_init1")
    try:
        if libc.inotify_add_watch(fd, os.fsencode(path), 1) < 0:
            raise OSError(ctypes.get_errno(), "inotify_add_watch (IN_ACCESS)")
        def accessed():
            try:
                return bool(os.read(fd, 4096))
            except BlockingIOError:
                return False
        yield accessed
    finally:
        os.close(fd)


def HiddenRead(w):
    _, private, listing = policy(w)
    describe(w, data=True)
    shared = w.request().record()
    need(within(shared, w.store), "open fixture did not go to the shared store")
    listing.unlink()
    before, private_before = snapshot(w.store), snapshot(private)
    env, local = worker(w, "worker-fixture")
    changed = change_tree(w)
    with access_watch(w.data) as accessed:
        w.data.read_bytes()
        need(accessed(), "data-read observer did not see its control read")
        call = w.request("--commit", w.head, env=env)
        answer_read = accessed()
        new = w.request("--commit", changed, env=env).record()
        run_read = accessed()
    issues = []
    if f"runner: answered from {shared}" not in call.text:
        issues.append("worker with unreadable hidden list ran instead of answering from the open record")
    if answer_read or run_read:
        issues.append("worker reread unchanged data instead of reusing its shared hash")
    if not within(new, local) or not within(Path(observation(new)["checkout"]), Path(env["TMPDIR"])):
        issues.append("worker did not keep the run and checkout within its session")
    if snapshot(w.store) != before or snapshot(private) != private_before:
        issues.append("worker wrote into a shared store")
    redacted = forecast(w, "--commit", changed, env=env)
    if str(w.suite) in redacted or str(new) in redacted or "passed" in redacted:
        issues.append("hidden worker record exposed its details in forecast")
    need(not issues, "; ".join(issues))


def S19_own_lookups(w):
    """S19's neighbours (added after verification 1 of stage 2): with the store's environment
    stated, the runner's own lookups do not use the caller's settings either: the programs it
    starts itself (Git) are found on the stated search path, and `~` in a named path is the
    account's home, not the caller's HOME."""
    git = shutil.which("git")
    need(git is not None, "fixture needs git on this machine")
    stated = os.pathsep.join(dict.fromkeys([str(Path(git).parent), *os.defpath.split(os.pathsep)]))
    (w.store / "config.toml").write_text("[environment]\nPATH = " + json.dumps(stated) + '\nLANG = "C"\n')
    account = Path(pwd.getpwuid(os.getuid()).pw_dir)
    spelled = "~/" + os.path.relpath(w.data.resolve(), account)
    path = describe(w)
    path.write_text(path.read_text() + "data = " + json.dumps([spelled]) + "\n")
    first = w.request(env={"HOME": str(account)}).record()
    nowhere = w.root / "caller-path-without-git"
    nowhere.mkdir()
    home = w.root / "caller-home" / "a" / "b" / "c" / "d" / "e" / "f" / "g" / "h"
    home.mkdir(parents=True)
    problems = []
    moved = w.request(env={"HOME": str(home)})
    if f"runner: answered from {first}" not in moved.text:
        problems.append(f"a caller HOME changed what `~` in a named data path names (exit {moved.code})")
    bare = w.request(env={"PATH": str(nowhere)})
    if f"runner: answered from {first}" not in bare.text:
        problems.append(f"a caller PATH without Git was not answered from the stated search path (exit {bare.code})")
    need(not problems, "; ".join(problems))
