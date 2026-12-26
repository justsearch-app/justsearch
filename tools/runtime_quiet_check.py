#!/usr/bin/env python3
"""Check what a native library sees as a directly started OCR runner loads it."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile


FIXTURE = r"""
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

__attribute__((constructor))
static void check_environment(void) {
    const char *value = getenv("ORT_DISABLE_TELEMETRY");
    fputs(value && strcmp(value, "1") == 0 ? "fixture: telemetry off\n"
                                          : "fixture: telemetry on\n", stderr);
}

const struct OrtApiBase *OrtGetApiBase(void) {
    return NULL;
}
"""


def check(folder, cargo_options):
    library = folder / "runtime-fixture.so"
    subprocess.run(["cc", "-shared", "-fPIC", "-x", "c", "-", "-o", str(library)],
                   input=FIXTURE, text=True, check=True)
    model = folder / "model"
    model.write_bytes(b"fixture")
    spec = {"path": str(model), "sha256": hashlib.sha256(model.read_bytes()).hexdigest()}
    dictionary = folder / "inference.yml"
    dictionary.write_text("PostProcess:\n  character_dict:\n  - a\n", encoding="utf-8")
    request = json.dumps({
        "library": str(library), "threads": 1, "dictionary_yml": str(dictionary),
        "models": dict.fromkeys(("det", "ori", "rec"), spec),
    }) + "\n"
    runner = ["cargo", "run", "--offline", "--quiet", "--manifest-path",
              "programs/jsr-ocr/Cargo.toml", *cargo_options]
    for value in (None, "0", "", "1"):
        environment = os.environ.copy()
        if value is None:
            environment.pop("ORT_DISABLE_TELEMETRY", None)
        else:
            environment["ORT_DISABLE_TELEMETRY"] = value
        result = subprocess.run(runner, input=request, env=environment,
                                capture_output=True, text=True, check=True)
        if json.loads(result.stdout) != {"error": f"runtime {library}: null API base"}:
            raise RuntimeError(f"runner did not reach fixture: {result.stdout}{result.stderr}")
        if "fixture: telemetry off" not in result.stderr.splitlines():
            if "fixture: telemetry on" in result.stderr.splitlines():
                setting = "unset" if value is None else repr(value)
                raise RuntimeError(f"native library loaded with telemetry on (caller setting {setting})")
            raise RuntimeError(f"library constructor did not report: {result.stderr}")


if __name__ == "__main__":
    try:
        with tempfile.TemporaryDirectory(prefix="runtime-quiet-") as directory:
            check(Path(directory), sys.argv[1:])
    except (OSError, RuntimeError, subprocess.SubprocessError, ValueError) as error:
        sys.exit(f"CHECK FAILED: {error}")
    print("runtime telemetry switch present at library load with caller setting unset, 0, empty and 1")
