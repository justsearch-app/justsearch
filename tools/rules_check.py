#!/usr/bin/env python3
"""Check workspace layers and owners of files written by the product."""
from pathlib import Path
from collections import deque
import re
import sys
import tomllib


LAYERS = {part: layer for layer, parts in enumerate((
    "record confine", "sys tokenize embed pdf office wordindex render pictures places recognize runner-transport update", "extract store scans meaning look listen walk", "settings", "engine", "api", "jsr"
)) for part in parts.split()}


def dependencies(manifest):
    for key in ("dependencies", "dev-dependencies", "build-dependencies"):
        yield from manifest.get(key, {}).items()
    for target in manifest.get("target", {}).values():
        yield from dependencies(target)


def layers(root):
    errors = []
    workspace = tomllib.loads((root / "Cargo.toml").read_text())["workspace"].get("dependencies", {})
    parts = [p for p in sorted((root / "crates").iterdir()) if p.is_dir()]
    manifests = {p.name: tomllib.loads((p / "Cargo.toml").read_text()) for p in parts}
    names = {m["package"]["name"]: part for part, m in manifests.items()}
    for part, manifest in manifests.items():
        path = f"crates/{part}/Cargo.toml"
        if part not in LAYERS:
            errors.append(f"rule 8: {path}: part has no layer")
            continue
        for name, spec in dependencies(manifest):
            if isinstance(spec, dict) and spec.get("workspace"):
                spec = workspace.get(name, {})
            package = spec.get("package", name) if isinstance(spec, dict) else name
            if package != "jsr" and not package.startswith("jsr-"):
                continue
            dependency = names.get(package)
            if dependency not in LAYERS:
                errors.append(f"rule 8: {path}: {package} has no layer")
            elif LAYERS[dependency] >= LAYERS[part]:
                errors.append(f"rule 8: {path}: {package} is not in a lower layer")
    return errors


# The models place has no writer until the models part is implemented. The
# settings and run parts use the same OS file primitives, through their own paths.
# The run's journal and the scheduler's entries are kept by the library's personal part.
WRITE_OWNERS = {
    "index": ("crates/store/src/",),
    "settings": ("crates/settings/src/",),
    "run": ("crates/jsr/src/personal.rs", "crates/jsr/src/personal/", "crates/api/src/personal/"),
    "models": ("crates/models/src/",),
}
PLACE_IO = "crates/sys/src/owned.rs"
# Works as root, in a folder of its own, and carries as little as possible: nothing of `sys`.
ROOT_HELPER = "crates/update/src/bin/justsearch-renew.rs"
FILE_WRITES = re.compile(
    r"\b(?:(?:fs|File)\s*::\s*(?:write|copy|rename|create|create_new)|"
    r"create_dir(?:_all)?|remove_(?:file|dir|dir_all)|hard_link|"
    r"(?:symlink|symlink_dir|symlink_file))\s*\("
    r"|\.\s*(?:create|create_new|append|truncate)\s*\(\s*true\b"
)
PLACE_WRITES = re.compile(
    r"\bowned\s*::\s*(?:ensure|replace|lock|append|journal_append|remove_pending|reset_scratch|remove_entry|make_folders)\s*\("
)
USE = re.compile(r"\buse\s+([^;]+);")
USE_TOKEN = re.compile(r"::|\b\w+\b|[{},*]")
FS_FUNCTIONS = {
    "write", "copy", "rename", "create_dir", "create_dir_all", "remove_file",
    "remove_dir", "remove_dir_all", "hard_link", "symlink", "symlink_dir", "symlink_file",
}
RUST_TRIVIA = re.compile(
    r'(?P<raw>b?r(?P<hash>#*)"(?s:.*?)"(?P=hash))'
    r'|//[^\n]*|/\*(?s:.*?)\*/|b?"(?:\\.|[^"\\])*"'
    r"|b?'(?:\\.|[^'\\])'"
)

TEST_ITEM = re.compile(r"#\[cfg\([^\]]*(?:\btest\b|feature\s*=\s*PLANTED)\s*[^\]]*\)\][^;{}]*\{")


def mask(text):
    return "".join("\n" if c == "\n" else " " for c in text)


def without_fixture_items(code, relative):
    # Test-only cfg items are already distinguishable from production source.
    # The runner fixture also exercises separately built, non-test runner programs.
    fixture = re.compile(r"\bfn share_test_owner<[^{}]*\{")
    starts = list(TEST_ITEM.finditer(code))
    if relative == "crates/runner-transport/src/lib.rs":
        starts += list(fixture.finditer(code))
    for start in reversed(starts):
        braces = 1
        for end in re.finditer(r"[{}]", code[start.end():]):
            braces += 1 if end[0] == "{" else -1
            if not braces:
                end = start.end() + end.end()
                code = code[:start.start()] + mask(code[start.start():end]) + code[end:]
                break
    return code


def imports(code):
    """Unpack the names and aliases of Rust use trees."""
    for statement in USE.finditer(code):
        tokens = deque(USE_TOKEN.findall(statement[1]))

        def take(wanted):
            if tokens and tokens[0] == wanted:
                tokens.popleft()
                return True
            return False

        def branch(prefix):
            take("::")
            if take("{"):
                while tokens and tokens[0] != "}":
                    yield from branch(prefix)
                    if not take(","):
                        break
                take("}")
            elif tokens:
                name = tokens.popleft()
                path = prefix if name == "self" else (*prefix, name)
                if take("::"):
                    yield from branch(path)
                elif path:
                    yield path, tokens.popleft() if take("as") and tokens else path[-1]

        yield from branch(())


def file_writes(code):
    yield from FILE_WRITES.finditer(code)
    functions, modules, files, builders = set(), {"fs"}, {"File"}, {"DirBuilder"}
    imported = list(imports(code))
    modules.update(name for path, name in imported if path[-1:] == ("fs",))
    for path, name in imported:
        if not path or not name:
            continue
        if len(path) >= 2 and path[-2] in modules | {"unix", "windows"}:
            if path[-1] in FS_FUNCTIONS:
                functions.add(name)
            elif path[-1] == "*":
                functions.update(FS_FUNCTIONS)
            elif path[-1] == "File":
                files.add(name)
            elif path[-1] == "DirBuilder":
                builders.add(name)

    def alternatives(names):
        return "(?:" + "|".join(sorted(re.escape(name) for name in names)) + ")"

    # Calls, rather than imports alone, decide whether the file has a writer.
    if functions:
        yield from re.finditer(r"\b" + alternatives(functions) + r"\s*\(", code)
    yield from re.finditer(
        r"\b" + alternatives(modules) + r"\s*::\s*" + alternatives(FS_FUNCTIONS) + r"\s*\(", code
    )
    yield from re.finditer(
        r"\b" + alternatives(files) + r"\s*::\s*(?:create|create_new)\s*\(", code
    )
    builder = r"\b" + alternatives(builders) + r"\s*::\s*"
    constructor = builder + r"new\s*\(\s*\)"
    yield from re.finditer(builder + r"create\s*\(", code)
    yield from re.finditer(constructor + r"(?:\s*\.\s*\w+\s*\([^;{}]*?\))*?\s*\.\s*create\s*\(", code)
    variables = set(re.findall(
        r"\blet\s+(?:mut\s+)?(\w+)\b[^;{}]*?=\s*(?:std\s*::\s*)?(?:fs\s*::\s*)?"
        + constructor, code
    ))
    variables.update(re.findall(
        r"\b(\w+)\s*:\s*(?:&\s*(?:mut\s+)?)?(?:(?:std|fs)\s*::\s*)*"
        + alternatives(builders) + r"\b", code
    ))
    if variables:
        yield from re.finditer(
            r"\b" + alternatives(variables) + r"(?:\s*\.\s*\w+\s*\([^;{}]*?\))*?\s*\.\s*create\s*\(", code
        )


def write_owners(root):
    errors = []
    sources = sorted(root.glob("crates/*/src/**/*.rs"))
    test_modules = {
        source.with_name(name + ".rs")
        for source in sources
        for name in re.findall(r"#\[cfg\(test\)\]\s*mod (\w+);", source.read_text())
    }
    for source in sources:
        if source in test_modules:
            continue
        relative = source.relative_to(root).as_posix()
        text = source.read_text().replace('feature = "planted"', "feature = PLANTED")
        code = RUST_TRIVIA.sub(lambda match: mask(match[0]), text)
        code = without_fixture_items(code, relative)
        owner = next((name for name, paths in WRITE_OWNERS.items() if any(
            relative.startswith(path) if path.endswith("/") else relative == path
            for path in paths
        )), None)
        for calls, allowed in ((file_writes, owner == "index" or relative in (PLACE_IO, ROOT_HELPER)),
                               (PLACE_WRITES.finditer, owner in ("settings", "run", "models"))):
            if allowed:
                continue
            lines = sorted({code.count("\n", 0, match.start()) + 1 for match in calls(code)})
            for line in lines:
                errors.append(f"rule 9: {relative}:{line}: file write outside its owner")
    return errors


def native_boundary(root):
    errors = []
    bindings = tuple(f"crates/confine/src/{name}.rs" for name in ("native", "media", "page", "memory"))
    workspace = tomllib.loads((root / "Cargo.toml").read_text())["workspace"]["lints"]
    if workspace["rust"].get("unsafe_code") != "forbid":
        errors.append("rule 2: workspace must forbid unsafe code")
    for path in root.glob("crates/*/Cargo.toml"):
        if path.parent.name not in LAYERS:  # Rule 8 rejects unknown parts.
            continue
        actual = tomllib.loads(path.read_text()).get("lints")
        expected = {"workspace": True}
        if path.parent.name == "confine":
            expected = {**workspace, "rust": {**workspace["rust"], "unsafe_code": "deny"}}
        if actual != expected:
            errors.append(f"rule 2: unexpected lint table in {path.relative_to(root)}")
    for path in root.glob("crates/**/*.rs"):
        relative = path.relative_to(root).as_posix()
        if relative in bindings:
            continue
        code = RUST_TRIVIA.sub(" ", path.read_text())
        if re.search(r"\bunsafe\b|\b(?:allow|expect)\s*\([^)]*\bunsafe_code\b", code):
            errors.append(f"rule 2: unsafe code outside {' and '.join(bindings)} in {relative}")
    return errors


def main():
    if len(sys.argv) > 2:
        sys.exit("usage: rules_check.py [checkout]")
    root = Path(sys.argv[1] if len(sys.argv) == 2 else ".")
    errors = native_boundary(root) + layers(root) + write_owners(root)
    for error in errors:
        print(f"RULE BROKEN: {error}")
    if not errors:
        print("rule 8: layers checked")
        print("rule 9: settings, models, run and store file owners checked")
    return int(bool(errors))


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, ValueError, KeyError) as error:
        sys.exit(f"RULE BROKEN: rules 8 and 9: {error}")
