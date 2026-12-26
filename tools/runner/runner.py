"""Run committed check suites and keep their evidence in a local store."""

import argparse
from collections import deque
from contextlib import contextmanager, nullcontext, suppress
import ctypes
from datetime import datetime, timezone
import fcntl
import getpass
import gzip
import hashlib
import itertools
import json
import math
import os
from pathlib import Path
import pwd
import re
import shlex
import shutil
import signal
import stat
import subprocess
import sys
import tempfile
import time
import tomllib
from uuid import uuid4


SETTINGS = ("PATH", "LANG", "LC_ALL", "LC_CTYPE", "TZ")
ENVIRONMENT = (*SETTINGS, "HOME", "USER", "LOGNAME")
SIGNALS = (signal.SIGHUP, signal.SIGINT, signal.SIGTERM)
VERDICTS = ("failed", "unverified", "passed", "no cases")
STORE_AREAS = ("data-hashes", "locks", "records", "requests")
SCHEMA = 1


class RunnerError(Exception):
    pass


class Interrupted(RunnerError):
    pass


def now():
    return datetime.now(timezone.utc).isoformat(timespec="microseconds")


def message(value):
    print(f"runner: {value}", flush=True)


def warn(value):
    print(f"runner: warning: {value}", file=sys.stderr, flush=True)


def encoded(value):
    return json.dumps(value, sort_keys=True, ensure_ascii=True).encode()


def digest(value):
    return hashlib.sha256(encoded(value)).hexdigest()


def hash_file(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def identity(path):
    info = path.stat()
    if not stat.S_ISREG(info.st_mode):
        raise ValueError(f"not a regular file: {path}")
    return [info.st_size, info.st_mtime_ns, info.st_ctime_ns, info.st_ino, info.st_dev]


def write_json(path, value):
    path.write_bytes(encoded(value) + b"\n")


def read_json(path):
    return json.loads(path.read_bytes())


def store_path(root, *parts):
    path = root.joinpath(*parts)
    if not path.is_relative_to(root) or path.resolve() != path:
        raise OSError(f"invalid store path: {path}")
    return path


def stores_overlap(first, second):
    return first == second or any(first.is_relative_to(second / area)
                                  or second.is_relative_to(first / area) for area in STORE_AREAS)


def store_write(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    pending = path.with_name(f".{uuid4().hex}.tmp")
    try:
        write_json(pending, value)
        pending.replace(path)
    finally:
        pending.unlink(missing_ok=True)


def adopt_descendants():
    # Adopt orphaned descendants even when they leave their original process group.
    if ctypes.CDLL(None, use_errno=True).prctl(36, 1, 0, 0, 0) != 0:  # PR_SET_CHILD_SUBREAPER
        raise OSError(ctypes.get_errno(), "could not supervise descendants")


def stop_children():
    children = Path(f"/proc/self/task/{os.getpid()}/children")
    # Recheck after reaping each generation: killing a child can expose more children.
    while pids := [int(pid) for pid in children.read_text().split()]:
        for pid in pids:
            with suppress(ProcessLookupError):
                os.kill(pid, signal.SIGKILL)
        for pid in pids:
            os.waitpid(pid, 0)


class Processes:
    """Supervise one command at a time even if the invoking process disappears."""

    def __init__(self, parent):
        self.parent = parent
        self.interrupted = False
        adopt_descendants()
        for sig in SIGNALS:
            signal.signal(sig, self.stop)

    def stop(self, *_):
        self.interrupted = True

    def check(self, deadline=None):
        if self.interrupted or os.getppid() != self.parent:
            raise Interrupted("interrupted")
        if deadline is not None and time.monotonic() >= deadline:
            raise Interrupted("time limit reached")

    def run(self, command, cwd, env, output, deadline=None):
        self.check(deadline)
        process = subprocess.Popen(command, cwd=cwd, env=env, stdout=output,
                                   stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL,
                                   start_new_session=True)
        try:
            while True:
                self.check(deadline)
                try:
                    return process.wait(timeout=0.1)
                except subprocess.TimeoutExpired:
                    continue
        finally:
            if process.returncode is None:
                process.kill()
            process.wait()
            stop_children()

    def capture(self, command, cwd, env):
        with tempfile.TemporaryFile() as output:
            code = self.run(command, cwd, env, output, time.monotonic() + 30)
            output.seek(0)
            result = output.read().decode(errors="replace").strip()
        if code:
            raise RunnerError(f"{shlex.join(command)} exited {code}: {result}")
        return result


def expand_account_home(path, environment):
    if environment is not None and isinstance(path, str) and (path == "~" or path.startswith("~/")):
        return environment["HOME"].rstrip("/") + path[1:] or "/"
    return path


def absolute(path, base, environment):
    return (base / Path(expand_account_home(path, environment)).expanduser()).resolve()


class Store:
    def __init__(self):
        shared = os.environ.get("CHECK_RUNNER_STORE")
        if not shared or not Path(shared).is_dir():
            raise RunnerError("CHECK_RUNNER_STORE must name an existing folder")
        self.shared = Path(shared).resolve()
        config = self.shared / "config.toml"
        try:
            self.config = tomllib.loads(config.read_text())
        except FileNotFoundError:
            self.config = {}
        self.environment = None
        if "environment" in self.config:
            settings = self.config["environment"]
            if not isinstance(settings, dict) or any(
                name not in SETTINGS or not isinstance(value, str) for name, value in settings.items()
            ):
                raise RunnerError("environment must give string values for " + ", ".join(SETTINGS))
            account = pwd.getpwuid(os.getuid())
            self.environment = settings | dict(HOME=account.pw_dir, USER=account.pw_name, LOGNAME=account.pw_name)
        self.private = None
        if hidden := self.config.get("hidden_store"):
            self.private = absolute(hidden, self.shared, self.environment)
            if stores_overlap(self.private, self.shared):
                raise RunnerError("hidden_store overlaps the shared store's record, cache or accounting paths")
        self.hidden_folders = []
        if path := self.config.get("hidden_folders_file"):
            try:
                self.hidden_folders = [
                    Path(line.strip())
                    for line in absolute(path, self.shared, self.environment).read_text().splitlines()
                    if line.strip()
                ]
                if any(not folder.is_absolute() for folder in self.hidden_folders):
                    raise ValueError("hidden folders must be absolute")
                self.hidden_folders = [folder.resolve() for folder in self.hidden_folders]
            except (OSError, ValueError, RuntimeError):
                self.hidden_folders = None
        self.worker = None
        if temp := os.environ.get("TMPDIR"):
            parent = Path(temp).absolute().parent
            if (parent / ".am-session").is_file():
                base = parent / "evidence" if (parent / "evidence").is_dir() else Path(temp)
                self.worker = (base / "check-records").resolve()
                if not self.worker.is_relative_to(parent.resolve()) or any(
                    stores_overlap(self.worker, root)
                    for root in (self.shared, self.private) if root and self.worker != self.shared
                ):
                    raise RunnerError("worker store must be inside its session and separate from shared stores")
                self.maker = f"made by worker {parent.name}"
        if self.worker is None:
            self.maker = "outside a worker"
        self.starter = getpass.getuser() if self.environment is None else self.environment["USER"]

    def is_hidden(self, path):
        return self.hidden_folders is None or any(path.is_relative_to(root) for root in self.hidden_folders)

    def roots(self, hidden):
        roots = (self.worker, self.private if hidden else self.shared)
        if hidden and self.worker and self.hidden_folders is None:
            roots += (self.shared,)
        return tuple(dict.fromkeys(root for root in roots if root))

    def refuse(self, suite, words):
        for rule in self.config.get("refuse", []):
            name = rule.get("name")
            if ("path" in rule and suite == absolute(rule["path"], self.shared, self.environment)
                or name and any(word == name or word.endswith("/" + name) for word in words)):
                raise RunnerError(rule["reason"])


def walk_input(path, omit_python_cache, ancestors=()):
    real = path.resolve()
    opened = os.path.exists(path)  # the system decides; an unopenable link counts by its spelling
    if opened and real in ancestors:
        raise RunnerError(f"cyclic input folder: {path}")
    if path.is_symlink():
        yield path, real, os.readlink(path)
    yield path, real, None
    if opened and real.is_dir():
        for child in sorted(path.iterdir()):
            if omit_python_cache and (
                child.name == "__pycache__" and child.is_dir()
                or child.suffix == ".pyc" and child.is_file()
            ):
                continue
            yield from walk_input(child, omit_python_cache, (*ancestors, real))


def data_hash(path, roots, destination):
    stamp = identity(path)
    name = digest(str(path)) + ".json"
    for root in roots:
        try:
            memo = read_json(store_path(root, "data-hashes", name))
            if memo["identity"] == stamp and re.fullmatch(r"[a-f0-9]{64}", memo["sha256"]):
                return memo["sha256"]
        except (OSError, ValueError, TypeError, KeyError):
            continue
    result = hash_file(path)
    if identity(path) != stamp:
        raise RunnerError(f"data changed while hashing: {path}")
    if destination:
        try:
            store_write(store_path(destination, "data-hashes", name), {"identity": stamp, "sha256": result})
        except OSError as exc:
            warn(f"could not save data hash: {exc}")
    return result


class Repository:
    def __init__(self, path, revision, old, processes, environment):
        self.path = Path(path).resolve()
        self.processes = processes
        self.copies = set()
        if environment is None:
            environment = {name: os.environ[name] for name in ENVIRONMENT if name in os.environ}
        self.env = environment | dict(
            GIT_OPTIONAL_LOCKS="0", GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull,
        )
        self.commit = self.resolve(revision or "HEAD", "commit")
        if revision is None and self.git("status", "--porcelain", "--untracked-files=no"):
            raise RunnerError("tracked checkout changes; commit in a clone first")
        self.old = old

    def command(self, *args):
        return ["git", "-c", f"core.hooksPath={os.devnull}", "-c", "core.fsmonitor=false", *args]

    def git(self, *args):
        return self.processes.capture(self.command(*args), self.path, self.env)

    def resolve(self, rev, kind):
        return self.git("rev-parse", "--verify", "--end-of-options", f"{rev}^{{{kind}}}")

    def clone(self, destination, commit, output):
        if destination in self.copies:
            return
        for command, cwd in [
            (self.command("clone", "--quiet", "--shared", "--no-checkout", "--",
                          self.path, destination), self.path),
            (self.command("checkout", "--quiet", "--detach", commit), destination),
        ]:
            if self.processes.run(command, cwd, self.env, output):
                raise RunnerError(f"could not make clean checkout for {commit}")
        self.copies.add(destination)


PLACEHOLDER = re.compile(r"\{(checkout|evidence|tmp|suite|old_checkout)\}")


def expand(words, paths):
    return [PLACEHOLDER.sub(lambda match: str(paths.get(match[1], match[0])), word) for word in words]


def system_path(spelled):
    """The file the system opens by exactly this spelling, or a refusal: the system decides,
    not text (links, "..", missing folders, a trailing slash)."""
    try:
        seen = os.stat(spelled)
        real = Path(os.path.realpath(spelled, strict=True))
        same = os.stat(real)
    except OSError as error:
        raise RunnerError(f"missing or unreadable input: {spelled}: {error.strerror}") from None
    if (seen.st_dev, seen.st_ino) != (same.st_dev, same.st_ino):
        raise RunnerError(f"input names another file than the system opens: {spelled}")
    return real


def input_path(path, suite, environment):
    # Relative to the suite's real folder, where the command runs.
    spelled = os.path.expanduser(expand_account_home(path, environment))
    return system_path(os.path.join(suite, spelled))


def hidden_arguments(store, suite, words):
    if not store.hidden_folders:
        return False
    values = (word.split("=", 1)[1] for word in words if word.startswith("--") and "=" in word)
    for path in itertools.chain(words, values):
        with suppress(RunnerError):
            if path and store.is_hidden(system_path(os.path.join(suite, path))):
                return True
    return False


def arguments(spec, field):
    words = spec[field]
    if not isinstance(words, list) or not words or not all(isinstance(word, str) for word in words):
        raise RunnerError(f"{field} must be a nonempty array of strings")
    return words


class Suite:
    def __init__(self, suite, args, store):
        self.path = system_path(os.path.join(os.getcwd(), suite))
        store.refuse(self.path, expand(args, {"suite": self.path}))
        if not self.path.is_dir():
            raise RunnerError(f"suite must name an existing folder: {self.path}")
        try:
            self.spec = tomllib.loads((self.path / "suite.toml").read_text())
        except FileNotFoundError:
            self.spec = None
        spec = self.spec or {}
        forms = spec.get("forms", {})
        self.forms = {}
        self.default = spec.get("default_form")
        if not isinstance(forms, dict):
            raise RunnerError("forms must be a table")
        signatures = {}
        for name, form in forms.items():
            if not isinstance(form, dict):
                self.form_error(f"form {name!r} must be a table", forms)
            words, env, repeatable = form.get("args", []), form.get("env", {}), form.get("repeatable", False)
            if not (isinstance(words, list) and all(isinstance(word, str) for word in words)
                    and isinstance(env, dict) and all(isinstance(value, str) for value in env.values())
                    and isinstance(repeatable, bool)):
                self.form_error(f"invalid args, env or repeatable for form {name!r}", forms)
            signature = (tuple(words), tuple(sorted(env.items())))
            if signatures.setdefault(signature, repeatable) != repeatable:
                self.form_error("forms with the same args and env disagree on repeatable", forms)
            self.forms[name] = words, env, repeatable
        if "default_form" in spec and (not isinstance(self.default, str) or self.default not in self.forms):
            self.form_error("default_form must name a form", forms)

    @staticmethod
    def form_error(reason, forms):
        raise RunnerError(f"{reason}. Available forms: {', '.join(forms) or 'no forms stated'}")

    def select(self, name):
        name = self.default if name is None else name
        if name not in self.forms and (name is not None or self.forms):
            self.form_error("a form is required" if name is None else f"unknown form {name!r}", self.forms)
        return name


class Request:
    def __init__(self, suite, form, args, repo, store, temp):
        self.suite, self.spec = suite.path, suite.spec or {}
        self.described = suite.spec is not None
        self.form, self.own_arguments = form, bool(args)
        form_args, form_env, repeatable = suite.forms.get(form, ([], {}, self.described))
        self.answerable = repeatable and (form is None or not args)
        self.command = [*arguments(self.spec, "command"), *form_args, *args] if self.described else args
        self.comparison = self.spec.get("comparison")
        self.repo, self.store = repo, store
        paths = {name: temp / name for name in ("checkout", "evidence", "tmp", "old_checkout")}
        paths["suite"] = self.suite
        self.build = arguments(self.comparison, "build") if self.comparison is not None else []
        store.refuse(self.suite, expand(self.command, paths) + self.build)
        self.old = None
        if self.comparison is not None:
            if repo.old is None:
                raise RunnerError("comparison needs --old")
            self.old = repo.resolve(repo.old, "commit")
        folders = [self.suite, *(input_path(path, self.suite, store.environment)
                                 for path in self.spec.get("nested", []))]
        data = [input_path(path, self.suite, store.environment) for path in self.spec.get("data", [])]
        inputs = [(root, list(walk_input(root, index < len(folders))))
                  for index, root in enumerate(folders + data)]
        self.hidden = any(store.is_hidden(real) for _, rows in inputs for _, real, _ in rows)
        if not self.hidden and store.hidden_folders:
            words = expand([*form_args, *args], paths)
            # A checkout-relative argument can name a tracked link to a hidden path.
            if any(str(temp) in word for word in words):
                paths["evidence"].mkdir(exist_ok=True)
                paths["tmp"].mkdir(exist_ok=True)
                with (temp / "output").open("ab") as output:
                    repo.clone(paths["checkout"], repo.commit, output)
                    if self.old:
                        repo.clone(paths["old_checkout"], self.old, output)
            self.hidden = hidden_arguments(store, self.suite, words)
        self.roots = store.roots(self.hidden)
        self.destination = store.worker or (store.private if self.hidden else store.shared)
        names = set(ENVIRONMENT).union(self.spec.get("env", [])) - {"TMPDIR"}
        self.env = {name: os.environ[name] for name in names if name in os.environ}
        if store.environment is not None:
            self.env = {name: value for name, value in self.env.items() if name not in ENVIRONMENT}
            self.env.update(store.environment)
        self.env.update(form_env)
        invocation = [str(self.suite), self.command, self.comparison is not None]
        if form is not None:
            invocation.extend((form, self.own_arguments))
        self.invocation = digest(invocation)
        exact = self.spec.get("commit_id", False)
        probes = {
            probe: repo.processes.capture(shlex.split(probe), self.suite, {"TMPDIR": str(temp)} | self.env)
            for probe in self.spec.get("tools", [])
        }
        parts = []
        for index, (root, rows) in enumerate(inputs):
            entries = []
            for path, real, link in rows:
                if link is not None:
                    content = ["link", link]
                elif path.is_symlink() and not os.path.exists(path):
                    continue  # The system cannot open it (dangling, or a missing folder before ".."); its spelling is included.
                elif real.is_dir():
                    content = ["directory"]
                elif real.is_file():
                    checksum = (data_hash(real, self.roots, self.destination) if index >= len(folders)
                                else hash_file(real))
                    content = ["file", real.stat().st_mode & 0o111, checksum]
                else:
                    raise RunnerError(f"missing or non-regular input: {path}")
                entries.append([str(path.relative_to(root)), content])
            parts.append({"path": str(root), "sha256": digest(entries)})
        self.key = {
            "schema": SCHEMA, "tree": repo.resolve(repo.commit, "tree"),
            "old_tree": repo.resolve(self.old, "tree") if self.old else None,
            "commit_id": repo.commit if exact else None, "old_commit_id": self.old if exact else None,
            "suites": parts[:len(folders)], "data": parts[len(folders):], "command": self.command,
            "env": dict.fromkeys(names) | self.env,
            "tools": probes, "runner_python": sys.version,
        }
        if store.environment is not None:
            self.key["env"].setdefault("TMPDIR", "{tmp}")
        if form is not None:
            self.key.update(form=form, own_arguments=self.own_arguments)
        self.key_id = digest(self.key)


def storage_info(path):
    return {"identity": identity(path), "sha256": hash_file(path)}


def record_folders(roots, key=None):
    for root in roots:
        pattern = f"{key}/*" if key else "*/*"
        yield from (path for path in (root / "records").glob(pattern)
                    if not path.name.startswith("."))


def read_record(path, verify_files=False):
    raw = store_path(path, "record.json").read_bytes()
    if hashlib.sha256(raw).hexdigest() != store_path(path, "record.sha256").read_text().strip():
        raise ValueError("metadata checksum mismatch")
    record = json.loads(raw)
    if record["schema"] != SCHEMA or record["verdict"] not in VERDICTS:
        raise ValueError("unsupported record")
    if verify_files:
        if not store_path(path, "files").is_dir():
            raise ValueError("missing evidence directory")
        for name, expected in record["inventory"].items():
            file = store_path(path, name)
            if identity(file) != expected["identity"] and hash_file(file) != expected["sha256"]:
                raise ValueError(f"stored file has changed: {name}")
    return record


def kept_record(request, redact=False):
    if not request.answerable:
        return None
    path = max(record_folders(request.roots, request.key_id), key=lambda p: p.name, default=None)
    if path is None:
        return None
    try:
        record = read_record(path, verify_files=True)
        if record["key"] != request.key:
            raise ValueError("key mismatch")
        if request.form is not None and (record.get("form") != request.form or record.get("own_arguments") is not False):
            raise ValueError("record was not made for this form without own arguments")
        return path, record
    except (OSError, ValueError, KeyError, TypeError) as exc:
        warn("damaged record ignored" if redact else f"damaged record ignored at {path}: {exc}")
        return None


def forecast_row(request, kept):
    row = {"suite": str(request.suite), "form": request.form, "own_arguments": request.own_arguments}
    if request.hidden or (kept and kept[1]["hidden"]):
        return {"suite": "<hidden suite>", "hidden": True, "state": "kept" if kept else "to run",
                **({} if kept else {"samples": [], "estimate_seconds": None, "note": None})}
    if kept:
        _, record = kept
        row.update(state="kept", note="no forms stated" if request.form is None else None)
        row.update({name: record[name] for name in ("ended", "started_by", "maker", "verdict")})
        return row
    samples = []
    for path in sorted(record_folders(request.roots), key=lambda p: p.name, reverse=True):
        try:
            record = read_record(path)
            if record.get("invocation", record["form"]) == request.invocation and not record["hidden"]:
                samples.append({name: record[name] for name in ("seconds", "load_before", "load_after")})
                if len(samples) == 3:
                    break
        except (OSError, ValueError, KeyError, TypeError):
            continue
    estimate = sum(sample["seconds"] for sample in samples) / len(samples) if samples else None
    state, note = "to run", None
    if request.form is None:
        note = "no forms stated" if request.described else "no description: always runs"
    elif not request.answerable:
        state = "always runs"
        if request.own_arguments:
            note = "own arguments: always runs"
    return row | {"state": state, "samples": samples, "estimate_seconds": estimate, "note": note}


def print_forecast(row):
    if row["state"] == "kept":
        summary = "kept record exists" if row.get("hidden") else (
            f"kept {row['verdict']} at {row['ended']} by {row['started_by']} ({row['maker']})")
    else:
        samples = "; ".join(f"{s['seconds']:.2f}s, load {s['load_before']} to {s['load_after']}"
                            for s in row["samples"])
        summary = f"{row['state']} (estimate {samples or 'unavailable'})"
        if row["note"] == "own arguments: always runs":
            summary = "own arguments: " + summary
    if row.get("note") and row["note"] != "own arguments: always runs":
        summary += f"; {row['note']}"
    label = f" form {row['form']!r}" if row.get("form") is not None else ""
    message(f"{row['suite']}{label} — {summary}")


def evidence_file(root, path):
    return path.resolve().is_relative_to(root) and path.is_file()


def cases_summary(results, spec):
    rows = None
    if results is not None:
        try:
            rows = read_json(results)
            pointer = spec.get("cases", "")
            if pointer and not pointer.startswith("/"):
                raise ValueError("case pointer must start with '/'")
            for token in pointer.split("/")[1:]:
                token = token.replace("~1", "/").replace("~0", "~")
                if isinstance(rows, list) and not re.fullmatch(r"0|[1-9][0-9]*", token):
                    raise ValueError("invalid array index in case pointer")
                rows = rows[int(token)] if isinstance(rows, list) else rows[token]
        except (OSError, ValueError, KeyError, IndexError, TypeError) as exc:
            warn(f"could not read reported cases: {exc}")
            rows = None
    counts = dict.fromkeys(VERDICTS[:3], 0)
    cases = []
    for key, row in rows.items() if isinstance(rows, dict) else enumerate(rows if isinstance(rows, list) else []):
        if not isinstance(row, dict):
            continue
        fields = spec.get("case_id", [])
        case = " ".join(str(row.get(field, "")) for field in fields).strip() or str(key)
        status = row.get(spec.get("status", "status"))
        normalized = str(status).casefold()
        if normalized in ("pass", "passed", "ok"):
            verdict = "passed"
        elif normalized in ("fail", "failed", "error"):
            verdict = "failed"
        else:
            verdict = "unverified"
        counts[verdict] += 1
        seconds = row.get(spec.get("seconds"))
        cases.append({"case": case, "status": status, "verdict": verdict,
                      "seconds": seconds if type(seconds) in (int, float) and math.isfinite(seconds) else None})
    cases.sort(key=lambda row: -row["seconds"] if row["seconds"] is not None else math.inf)
    return next((verdict for verdict in counts if counts[verdict]), "no cases"), counts, cases


def programs(root, paths):
    for name in paths:
        path = root / name
        if evidence_file(root, path):
            profile = path.parent
            if profile.name in ("examples", "deps"):
                profile = profile.parent
            yield {"path": name, "profile": profile.name, "sha256": hash_file(path)}
        else:
            yield {"path": name, "profile": None, "sha256": None}


def publish(request, record, log, evidence, results):
    if request.destination is None:
        raise OSError("no hidden store is configured")
    bucket = store_path(request.destination, "records", request.key_id)
    bucket.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=".pending-", dir=bucket) as temporary:
        pending = Path(temporary)
        inventory, omitted = {}, {}
        # Each gzip member starts at a known byte. A hit can seek to the last 100 lines.
        with log.open("rb") as raw, (pending / "output.txt.gz").open("wb") as packed:
            tail = deque((len(line) for line in raw), maxlen=100)
            cutoff = raw.tell() - sum(tail)
            raw.seek(0)
            with gzip.GzipFile(fileobj=packed, mode="wb") as stream:
                while raw.tell() < cutoff:
                    stream.write(raw.read(min(1024 * 1024, cutoff - raw.tell())))
            record["output_tail_offset"] = packed.tell()
            with gzip.GzipFile(fileobj=packed, mode="wb") as stream:
                shutil.copyfileobj(raw, stream)
        inventory["output.txt.gz"] = storage_info(pending / "output.txt.gz")
        files = pending / "files"
        files.mkdir()
        limit = request.spec.get("keep_limit_bytes", 256 * 1024 * 1024)
        selected = set()
        for pattern in request.spec.get("keep", []):
            if Path(pattern).is_absolute() or ".." in Path(pattern).parts:
                raise ValueError(f"keep glob must stay inside evidence: {pattern}")
            selected.update(evidence.glob(pattern))
        ordered = itertools.chain([results] if results else [], sorted(selected - {results}))
        for path in ordered:
            if not evidence_file(evidence, path):
                continue
            name = str(path.relative_to(evidence))
            size = path.stat().st_size
            if size > limit:
                omitted[name] = {"size": size, "sha256": hash_file(path)}
                continue
            target = files / name
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(path, target)
            inventory[f"files/{name}"] = storage_info(target)
            limit -= size
        record.update(inventory=inventory, omitted=omitted)
        write_json(pending / "record.json", record)
        (pending / "record.sha256").write_text(hash_file(pending / "record.json") + "\n")
        request.repo.processes.check()
        final = bucket / f"{record['ended']}-{uuid4().hex}"
        pending.rename(final)
        return final


def event(request, waiting, started=None, seconds=0.0, answer=None):
    if request.destination is None:
        return
    ended = now()
    value = {"suite": str(request.suite), "started_by": request.store.starter,
             "form": request.form, "own_arguments": request.own_arguments,
             "maker": request.store.maker, "hidden": request.hidden or bool(answer and answer["hidden"]),
             "ended": ended, "started": started, "seconds_run": seconds, "seconds_waiting": waiting,
             "kept_seconds": answer["seconds"] if answer else None}
    try:
        store_write(store_path(request.destination, "requests", f"{ended}-{uuid4().hex}.json"), value)
    except OSError as exc:
        warn(f"could not save request accounting: {exc}")


@contextmanager
def lock(request):
    if not request.described or request.destination is None:
        yield 0.0
        return
    try:
        path = store_path(request.destination, "locks", request.key_id)
        path.parent.mkdir(parents=True, exist_ok=True)
        stream = path.open("ab")
    except OSError as exc:
        warn(f"could not open request lock: {exc}")
        yield 0.0
        return
    waited = 0.0
    with stream:
        while True:
            request.repo.processes.check()
            try:
                fcntl.flock(stream, fcntl.LOCK_EX | fcntl.LOCK_NB)
                break
            except BlockingIOError:
                if not waited:
                    message("waiting for another request with the same key")
                    waited = time.monotonic()
                time.sleep(0.1)
        yield time.monotonic() - waited if waited else 0.0


def output_tail(path, offset):
    message(f"whole output {path}")
    with path.open("rb") as stream:
        stream.seek(offset)
        with gzip.GzipFile(fileobj=stream) as tail:
            for line in tail:
                print(line.decode(errors="replace").rstrip("\n"))


def execute(request, fresh, waiting, work):
    repo, spec, store = request.repo, request.spec, request.store
    if not request.command:
        raise RunnerError("an undescribed suite needs a command after --")
    paths = {name: work / name for name in ("checkout", "evidence", "tmp", "old_checkout")}
    paths["suite"] = request.suite
    evidence, log = paths["evidence"], work / "output"
    evidence.mkdir(exist_ok=True)
    paths["tmp"].mkdir(exist_ok=True)
    with log.open("ab") as output:
        repo.clone(paths["checkout"], repo.commit, output)
        if request.old:
            repo.clone(paths["old_checkout"], request.old, output)
        started, start, load = now(), time.monotonic(), os.getloadavg()
        timeout = spec.get("timeout_seconds")
        deadline = start + timeout if timeout is not None else None
        try:
            if request.old:
                build_tmp = work / "build-tmp"
                build_tmp.mkdir()
                code = repo.processes.run(request.build, paths["old_checkout"],
                                          {"TMPDIR": str(build_tmp)} | request.env, output, deadline)
                if code:
                    with log.open("rb") as stream:
                        for line in deque(stream, maxlen=100):
                            print(line.decode(errors="replace").rstrip("\n"))
                    raise RunnerError(f"old checkout build exited {code}")
            code = repo.processes.run(expand(request.command, paths), request.suite,
                                      {"TMPDIR": str(paths["tmp"])} | request.env, output, deadline)
            if code < 0:
                raise Interrupted(f"suite stopped by signal {-code}")
        finally:
            ended, seconds, after = now(), time.monotonic() - start, os.getloadavg()
            event(request, waiting, started, seconds)
    verdict, final = "no cases", None
    try:
        results = evidence / spec["results"] if "results" in spec else None
        if results is not None and not evidence_file(evidence, results):
            results = None
        verdict, counts, cases = cases_summary(results, spec)
        record = {
            "schema": SCHEMA, "key": request.key, "suite": str(request.suite), "form": request.form,
            "invocation": request.invocation, "own_arguments": request.own_arguments,
            "hidden": request.hidden, "commit": repo.commit, "old_commit": request.old,
            "started": started, "ended": ended, "seconds": seconds, "load_before": load, "load_after": after,
            "exit": code, "verdict": verdict, "case_counts": counts, "cases": cases,
            "started_by": store.starter, "maker": store.maker, "fresh_reason": fresh,
            "programs": list(programs(paths["checkout"], spec.get("programs", []))),
            "old_programs": list(programs(paths["old_checkout"], (request.comparison or {}).get("programs", []))),
        }
        final = publish(request, record, log, evidence, results)
    except (OSError, ValueError, TypeError, RuntimeError, Interrupted) as exc:
        warn(f"could not save record: {exc}")
    form = f" form {request.form!r}" if request.form is not None else ""
    message(f"ran{form} commit {repo.commit} in {seconds:.2f}s")
    message(f"verdict {verdict} (exit {code})")
    if final:
        message(f"record {final}")
    return code


def run_request(request, fresh, work):
    with lock(request) as waiting:
        kept = kept_record(request) if fresh is None else None
        print_forecast(forecast_row(request, kept))
        if kept is None:
            return execute(request, fresh, waiting, work)
        path, record = kept
        event(request, waiting, answer=record)
        form = f" form {request.form!r}" if request.form is not None else ""
        own = " with own arguments" if request.own_arguments else ""
        message(f"ran{form}{own} at {record['ended']} by {record['started_by']} ({record['maker']}) "
                f"on commit {record['commit']} in {record['seconds']:.2f}s")
        if record["verdict"] != "passed":
            output_tail(path / "output.txt.gz", record["output_tail_offset"])
        message(f"verdict {record['verdict']} (exit {record['exit']})")
        message(f"answered from {path}")
        return record["exit"]


def utc(value):
    result = datetime.fromisoformat(value)
    if result.tzinfo is None or result.utcoffset().total_seconds() != 0:
        raise ValueError("report bounds must be UTC")
    return result


def report(store, options):
    since = utc(options.since) if options.since else None
    until = utc(options.until) if options.until else None
    roots = dict.fromkeys((*store.roots(False), *store.roots(True)))
    groups = {}
    blocks = set()
    size = 0
    for root in roots:
        for path in itertools.chain([root], root.rglob("*")):
            try:
                info = path.lstat()
            except (FileNotFoundError, PermissionError):
                continue
            node = info.st_dev, info.st_ino
            if node not in blocks:
                size += info.st_blocks * 512
                blocks.add(node)
        for path in sorted((root / "requests").glob("*.json")):
            try:
                item = read_json(store_path(path.parent, path.name))
                ended = utc(item["ended"])
                if (since and ended < since) or (until and ended >= until):
                    continue
                key = item["suite"], item["started_by"], item["maker"], item.get("form")
                group = groups.setdefault(key, {"suite": key[0], "started_by": key[1], "seconds_run": 0.0,
                                                "maker": key[2], "form": key[3], "seconds_waiting": 0.0,
                                                "own_arguments": item.get("own_arguments"), "answers": []})
                if group["own_arguments"] != item.get("own_arguments"):
                    group["own_arguments"] = None
                group["seconds_run"] += item["seconds_run"]
                group["seconds_waiting"] += item["seconds_waiting"]
                if item["kept_seconds"] is not None:
                    group["answers"].append({"ended": item["ended"], "kept_seconds": item["kept_seconds"]})
            except (OSError, ValueError, TypeError, KeyError) as exc:
                warn(f"damaged request accounting ignored at {path}: {exc}")
    for group in groups.values():
        group["estimate_seconds_not_spent"] = sum(a["kept_seconds"] for a in group["answers"])
    note = "Runs started without the runner are not seen."
    result = {"groups": list(groups.values()), "bytes_on_disk": size, "note": note}
    if options.json:
        print(json.dumps(result))
    else:
        for group in groups.values():
            form = f" form {group['form']!r}" if group["form"] is not None else ""
            message(f"{group['suite']}{form} by {group['started_by']} ({group['maker']}) — ran {group['seconds_run']:.2f}s, "
                    f"waited {group['seconds_waiting']:.2f}s, {len(group['answers'])} answers, "
                    f"estimate of time not spent {group['estimate_seconds_not_spent']:.2f}s")
            for answer in group["answers"]:
                message(f"  answered at {answer['ended']}, kept run took {answer['kept_seconds']:.2f}s")
        message(f"store size on disk {size} bytes")
        message(note)
    return 0


class Parser(argparse.ArgumentParser):
    def error(self, message):
        raise RunnerError(message)


def parse_request():
    commands = ("run", "forecast", "report")
    if len(sys.argv) < 2 or sys.argv[1] not in commands:
        parser = Parser(description="Run committed suites and keep their evidence.")
        parser.add_argument("command", choices=commands)
        parser.parse_args()
    mode, *arguments = sys.argv[1:]
    parser = Parser(prog=f"runner.py {mode}")
    if mode == "report":
        parser.add_argument("--since")
        parser.add_argument("--until")
    else:
        if mode == "run":
            parser.add_argument("suite")
            parser.add_argument("--fresh")
        parser.add_argument("repo")
        parser.add_argument("--commit")
        parser.add_argument("--old")
        parser.add_argument("--form")
    if mode == "forecast":
        parser.add_argument("suites", nargs="+")
    if mode != "run":
        parser.add_argument("--json", action="store_true")
    extra = []
    if mode == "run" and "--" in arguments:
        index = arguments.index("--")
        arguments, extra = arguments[:index], arguments[index + 1:]
    return mode, parser.parse_intermixed_args(arguments), extra


def main(mode, options, extra, store, processes, work):
    if mode == "report":
        return report(store, options)
    repo = Repository(options.repo, options.commit, options.old, processes, store.environment)
    if mode == "run":
        if options.fresh is not None and not options.fresh.strip():
            raise RunnerError("--fresh needs a reason")
        suite = Suite(options.suite, extra, store)
        request = Request(suite, suite.select(options.form), extra, repo, store, work)
        return run_request(request, options.fresh, work)
    rows = []
    for selection in options.suites:
        path, _, command = selection.partition("::")
        args = shlex.split(command)
        suite = Suite(path, args, store)
        forms = [suite.select(options.form)] if options.form is not None else suite.forms or [None]
        forecasts = []
        for form in forms:
            request = Request(suite, form, args, repo, store, work)
            forecasts.append(forecast_row(request, kept_record(request, redact=request.hidden)))
        hidden = [row for row in forecasts if row.get("hidden")]
        rows.extend([max(hidden, key=lambda row: row["state"] == "kept")] if hidden else forecasts)
    runnable = [row for row in rows if row["state"] != "kept"]
    total = {"to_run": len(runnable), "estimate_seconds": sum(row["estimate_seconds"] or 0 for row in runnable),
             "without_estimate": sum(row["estimate_seconds"] is None for row in runnable)}
    if options.json:
        print(json.dumps({"suites": rows, "total": total}))
    else:
        for row in rows:
            print_forecast(row)
        message(f"total to run {total['to_run']} (estimate {total['estimate_seconds']:.2f}s "
                f"from available history, {total['without_estimate']} without estimate)")
    return 0


def supervise():
    try:
        mode, options, extra = parse_request()
        store = Store()
        temporary = (nullcontext() if mode == "report" else
                     tempfile.TemporaryDirectory(prefix="runner-", dir=os.environ.get("TMPDIR")))
        # Both processes inherit cleanup ownership. If the worker dies, the caller
        # reaps its descendants before removing the workspace and both checkouts.
        with temporary as directory:
            work = Path(directory).resolve() if directory is not None else None
            adopt_descendants()
            parent = os.getpid()
            child = os.fork()
            if child:
                def forward(sig, _):
                    # Signals can arrive after waitpid reaps the worker during cleanup.
                    with suppress(ChildProcessError, ProcessLookupError):
                        if os.waitid(os.P_PID, child, os.WEXITED | os.WNOHANG | os.WNOWAIT) is None:
                            os.kill(child, sig)

                for sig in SIGNALS:
                    signal.signal(sig, forward)
                code = os.waitstatus_to_exitcode(os.waitpid(child, 0)[1])
                stop_children()
                return code if code >= 0 else 128 - code
            os.setsid()
            return main(mode, options, extra, store, Processes(parent), work)
    except Interrupted as exc:
        message(exc)
        return 124
    except (RunnerError, OSError, ValueError, LookupError, TypeError, RuntimeError) as exc:
        message(exc)
        return 125


if __name__ == "__main__":
    sys.exit(supervise())
