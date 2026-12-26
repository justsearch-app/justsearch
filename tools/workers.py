"""Process pools and interruption cleanup for the check drivers (Linux)."""
from concurrent.futures import ProcessPoolExecutor
from contextlib import contextmanager
import multiprocessing
import os
from pathlib import Path
import signal
import sys


def seed_workers():
    value = os.environ.get("JSR_SEED_WORKERS", "4")
    if not value.isascii() or not value.isdecimal() or int(value) < 1:
        print("JSR_SEED_WORKERS must be a whole number of at least 1", file=sys.stderr)
        sys.exit(2)
    return int(value)


def report(seed, message):
    line = str(message).replace("\n", "\\n").replace("\r", "\\r")
    print(f"seed {seed}: {line}", flush=True)


def load():
    return " ".join(Path("/proc/loadavg").read_text().split()[:3])


def descendants(parent):
    children = {}
    for path in Path("/proc").glob("[0-9]*/stat"):
        try:
            fields = path.read_text().rsplit(")", 1)[1].split()
            children.setdefault(int(fields[1]), []).append(int(path.parent.name))
        except (OSError, ValueError, IndexError):
            continue
    result = []
    pending = [parent]
    while pending:
        pending = [pid for p in pending for pid in children.get(p, [])]
        result.extend(pending)
    return result


def send(pid, sig):
    try:
        os.kill(pid, sig)
    except ProcessLookupError:
        pass


@contextmanager
def stopping():
    """Stop only our descendants, including children that made their own sessions."""
    def stop(signum, frame):
        raise SystemExit(128 + signum)

    previous = {sig: signal.signal(sig, stop) for sig in (signal.SIGINT, signal.SIGTERM)}
    try:
        yield
    except BaseException:
        # Freeze dispatchers before taking a second snapshot of their subprocesses.
        for pid in descendants(os.getpid()):
            send(pid, signal.SIGSTOP)
        for pid in reversed(descendants(os.getpid())):
            send(pid, signal.SIGKILL)
        raise
    finally:
        for sig, handler in previous.items():
            signal.signal(sig, handler)


def initialize():
    signal.signal(signal.SIGINT, signal.SIG_IGN)
    signal.signal(signal.SIGTERM, signal.SIG_DFL)


def execute(function, args):
    try:
        return function(*args), None
    except BaseException as error:
        return None, f"worker failed: {type(error).__name__}: {error}"


def seeds(count, function, args):
    """Yield in seed order; worker exits and exceptions become failed seeds."""
    pool = ProcessPoolExecutor(max_workers=count, initializer=initialize,
                               mp_context=multiprocessing.get_context("fork"))
    try:
        with stopping():
            futures = []
            for arg in args:
                try:
                    futures.append(pool.submit(execute, function, arg))
                except Exception as error:
                    futures.append(error)
            for future in futures:
                try:
                    if isinstance(future, Exception):
                        raise future
                    yield future.result()
                except Exception as error:
                    yield None, f"worker failed: {type(error).__name__}: {error}"
    finally:
        pool.shutdown(wait=True, cancel_futures=True)
