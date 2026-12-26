#!/usr/bin/env python3
"""Enforce the native runtime boundary for the standalone model runners."""
from pathlib import Path
import re
import sys
import tomllib
sys.path.insert(0, str(Path(__file__).resolve().parent))
from rules_check import dependencies


PROGRAMS = ("jsr-ocr", "jsr-embed")
RUNTIME = "model-runtime"
NATIVE = Path("programs/model-runtime/src/native.rs")
RUNTIME_TYPE = re.compile(r"\b(?:ort|ort_sys|onnxruntime|rten|tract_onnx|libloading)\s*::")
RUNTIME_DEP = re.compile(r"(^|[-_])(ort|onnxruntime|rten|tract|libloading)([-_]|$)|jsr-model-runtime")
UNSAFE = re.compile(r"\bunsafe\s*(?:\{|fn\b|impl\b|extern\b|trait\b|\()|(?:allow|expect)\s*\([^)]*\bunsafe_code\b")


def errors(root):
    failures = []
    workspace = tomllib.loads((root / "Cargo.toml").read_text())["workspace"]
    for part in ("recognize", "embed"):
        base = root / "crates" / part
        spec = tomllib.loads((base / "Cargo.toml").read_text())
        for name, entry in dependencies(spec):
            if isinstance(entry, dict) and entry.get("workspace"):
                entry = workspace["dependencies"].get(name, {})
            package = entry.get("package", name) if isinstance(entry, dict) else name
            if RUNTIME_DEP.search(package):
                failures.append(f"P4-5: {part} names runtime dependency {name} ({package})")
        for source in base.rglob("*.rs"):
            if RUNTIME_TYPE.search(source.read_text()):
                failures.append(f"P4-5: {part} names a runtime type in {source.relative_to(root)}")

    for part in (*PROGRAMS, RUNTIME):
        relative = Path("programs") / part
        program = root / relative
        manifest = program / "Cargo.toml"
        if relative.as_posix() not in workspace.get("exclude", []) or not manifest.is_file():
            failures.append(f"rule 1: {relative} must be a named standalone Cargo project")
            continue
        spec = tomllib.loads(manifest.read_text())
        if "workspace" not in spec:
            failures.append(f"rule 1: {relative} must have its own Cargo workspace")
        if part in PROGRAMS:
            entry = spec.get("dependencies", {}).get("jsr-model-runtime", {})
            if not isinstance(entry, dict) or entry.get("path") != "../model-runtime":
                failures.append(f"rule 1: {relative} must use the shared model runtime")
            for name, entry in dependencies(spec):
                package = entry.get("package", name) if isinstance(entry, dict) else name
                if package != "jsr-model-runtime" and RUNTIME_DEP.search(package):
                    failures.append(f"rule 1: {relative} names a native dependency outside the runtime")
        main = program / "src" / ("lib.rs" if part == RUNTIME else "main.rs")
        if not re.search(r"#!\[(deny|forbid)\(unsafe_code\)\]", main.read_text()):
            failures.append(f"rule 2: {main.relative_to(root)} must deny unsafe code")
        for source in (program / "src").rglob("*.rs"):
            if source == root / NATIVE:
                continue
            text = source.read_text()
            code = "\n".join(line for line in text.splitlines() if not line.lstrip().startswith("//"))
            if part == RUNTIME and source == main:
                binding = r"#\[allow\(unsafe_code\)\]\s*mod native;"
                if not re.search(binding, code):
                    failures.append(f"rule 2: {main.relative_to(root)} must name {NATIVE}")
                code = re.sub(binding, "mod native;", code, count=1)
            if UNSAFE.search(code):
                failures.append(f"rule 2: unsafe native code outside {NATIVE}: {source.relative_to(root)}")
            if part in PROGRAMS and RUNTIME_TYPE.search(code):
                failures.append(f"rule 2: native runtime type outside {NATIVE}: {source.relative_to(root)}")
    if not (root / NATIVE).is_file():
        failures.append(f"rule 2: shared native file {NATIVE} absent")
    return failures


def main():
    root = Path(sys.argv[1] if len(sys.argv) > 1 else ".")
    failures = errors(root)
    for failure in failures:
        print("RULE BROKEN: " + failure)
    if not failures:
        print("rules 1 and 2: standalone runners and their shared native runtime checked")
    return int(bool(failures))


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, ValueError, KeyError) as error:
        sys.exit(f"RULE BROKEN: P4-5: {error}")
