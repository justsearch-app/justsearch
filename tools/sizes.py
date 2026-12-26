#!/usr/bin/env python3
"""Lines per part (docs/code-rules.md, rule 7): product code, tests, tooling, counted apart.

Usage: python3 -I tools/sizes.py <rust-core dir>
Prints per part, then per file (product and test lines). Product code: lines of crates/*/src/*.rs before a file's `#[cfg(test)]`; tests: from there on,
plus files named tests.rs and crates/*/tests/; tooling: tools/. Blank lines are not counted.
"""
import sys
import json
import subprocess
from pathlib import Path


def count(lines):
    return sum(1 for l in lines if l.strip())


def main(root):
    root = Path(root)
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--offline", "--format-version", "1"], cwd=root, text=True))
    declared = {d["name"] for p in metadata["packages"] if p["id"] in metadata["workspace_members"]
                for d in p["dependencies"] if d["source"] is not None and d["kind"] is None}
    tree = set(subprocess.check_output(
        ["cargo", "tree", "--offline", "-p", "jsr", "--edges", "normal", "--prefix", "none",
         "--format", "{p}", "--no-dedupe"], cwd=root, text=True).splitlines())
    external = {line for line in tree if " (" not in line}
    direct = {line.split()[0] for line in external} & declared
    print(f"libraries in jsr (host, normal dependencies): {len(tree) - 1} total; "
          f"{len(tree) - len(external) - 1} workspace, {len(external)} external "
          f"({len(direct)} declared, {len(external) - len(direct)} brought in)")
    total = {"product": 0, "tests": 0}
    print(f"{'part':10} {'product':>8} {'tests':>6} {'largest file (product lines)':>40}")
    for crate in sorted((root / "crates").iterdir()):
        prod = tests = 0
        largest = (0, "")
        for f in sorted(crate.rglob("*.rs")):
            lines = f.read_text(encoding="utf-8").splitlines()
            if f.name == "tests.rs" or "tests" in f.relative_to(crate).parts[:1]:
                tests += count(lines)
                continue
            cut = next((i for i, l in enumerate(lines) if l.strip() == "#[cfg(test)]"), len(lines))
            p = count(lines[:cut])
            prod += p
            tests += count(lines[cut:])
            largest = max(largest, (p, f.name))
        total["product"] += prod
        total["tests"] += tests
        print(f"{crate.name:10} {prod:8} {tests:6} {largest[1]:>32} {largest[0]:6}")
    tools = sorted(f for f in (root / "tools").iterdir() if f.is_file() and f.suffix in (".py", ".sh"))
    tooling = sum(count(f.read_text(encoding="utf-8").splitlines()) for f in tools)
    print(f"{'total':10} {total['product']:8} {total['tests']:6}   tooling {tooling}")
    print("per file (product, tests):")
    for crate in sorted((root / "crates").iterdir()):
        for f in sorted(crate.rglob("*.rs")):
            lines = f.read_text(encoding="utf-8").splitlines()
            if f.name == "tests.rs" or "tests" in f.relative_to(crate).parts[:1]:
                p, t = 0, count(lines)
            else:
                cut = next((i for i, l in enumerate(lines) if l.strip() == "#[cfg(test)]"), len(lines))
                p, t = count(lines[:cut]), count(lines[cut:])
            print(f"  {str(f.relative_to(root)):44} {p:6} {t:6}")
    for f in tools:
        print(f"  {str(f.relative_to(root)):44} tooling {count(f.read_text(encoding='utf-8').splitlines())}")


if __name__ == "__main__":
    main(sys.argv[1])
