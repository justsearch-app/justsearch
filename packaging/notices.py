#!/usr/bin/env python3
"""notices.py <target triple> <out.txt> [<title>=<file>]...: every licence text the shipped programs carry.

Reads the dependencies cargo really links (normal dependencies of the target) and the licence files the
vendored sources hold. A library without one of its own gets the stored standard text and its authors. A
library whose licence is neither a permissive one nor in NAMED stops the build: somebody has to look at it."""
import json
import re
import subprocess
import sys
from collections import defaultdict
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
MANIFESTS = [("Cargo.toml", ["-p", "jsr", "--features", "letter"]),
             ("programs/jsr-ocr/Cargo.toml", []), ("programs/jsr-embed/Cargo.toml", [])]
PERMISSIVE = {"0BSD", "MIT", "MIT-0", "Apache-2.0", "Apache-2.0 WITH LLVM-exception", "BSD-2-Clause", "BSD-3-Clause",
              "BSL-1.0", "CC0-1.0", "ISC", "Unicode-3.0", "Unlicense", "Zlib"}
# MPL-2.0 asks to say where the unchanged source is.
SYMPHONIA = ["symphonia", "symphonia-opus", *("symphonia-" + part for part in (
    "bundle-flac bundle-mp3 codec-aac codec-adpcm codec-alac codec-pcm codec-vorbis common core format-isomp4 "
    "format-ogg format-riff metadata").split())]
NAMED = {name: f"MPL-2.0. Its unchanged source: https://crates.io/crates/{name}" for name in ["option-ext", *SYMPHONIA]}
TEXTS = re.compile(r"(?i)^(licen[cs]e|copying|notice|unlicense|copyright)")


def packages(target):
    found = {}
    for manifest, more in MANIFESTS:
        tree = subprocess.run(["cargo", "tree", "--offline", "--locked", "--manifest-path", REPO / manifest, *more, "-e", "normal",
                               "--target", target, "--prefix", "none", "-f", "{p}|{l}"], check=True, capture_output=True, text=True).stdout
        for line in tree.splitlines():
            name, licence = line.removesuffix(" (*)").split("|")
            licence = licence.removesuffix(" (*)")
            parts = name.split(" ")
            if "(/" not in name:
                found[(parts[0], parts[1].removeprefix("v"))] = licence
    return found


def acceptable(licence):
    """One permissive choice of every AND part."""
    parts = re.split(r" AND ", licence.replace("(", "").replace(")", ""))
    return all(any(choice.strip() in PERMISSIVE for choice in re.split(r" OR |/", part)) for part in parts)


def main(target, out, *extra):
    standard = REPO / "packaging/licences/MIT.txt"
    texts, index = defaultdict(list), []
    for (name, version), licence in sorted(packages(target).items()):
        if not acceptable(licence) and name not in NAMED:
            sys.exit(f"notices: look at the licence of {name} {version}: {licence!r}")
        folder = REPO / "vendor" / f"{name}-{version}"
        if not folder.is_dir():
            folder = REPO / "vendor" / name
        files = [p for p in sorted(folder.iterdir()) if p.is_file() and TEXTS.match(p.name)]
        files += [p for p in sorted(folder.glob("assets/*")) if re.search(r"(?i)licen[cs]e", p.name)]
        index.append(f"{name} {version}: {NAMED.get(name, licence)}")
        for p in files:
            texts[p.read_text(errors="replace").strip()].append(f"{name} {version}")
        if not any(TEXTS.match(p.name) for p in files):
            package = re.search(r"(?m)^authors = (\[.*?\])", (folder / "Cargo.toml").read_text(), re.S)
            authors = ", ".join(json.loads(re.sub(r",\s*\]", "]", package[1]))) if package else "its authors"
            if "MIT" not in licence:
                stored = REPO / "packaging/licences" / f"{licence}.txt"
                if not stored.is_file():
                    sys.exit(f"notices: {name} {version} ({licence}) brings no licence text; store one as {stored}")
                texts[stored.read_text().strip()].append(f"{name} {version} (Copyright: {authors})")
            else:
                texts[standard.read_text().strip()].append(f"{name} {version} (Copyright: {authors})")
    # Data compiled into the program (crates/places/README.md).
    places = f"GeoNames, Natural Earth and Unicode CLDR place names={REPO / 'packaging/licences/place-names.txt'}"
    for item in (f"JustSearch: Apache-2.0={REPO / 'LICENSE'}", places, *extra):
        title, path = item.split("=", 1)
        index.append(title)
        texts[Path(path).read_text(encoding="utf-8-sig", errors="replace").replace("\r", "").strip()].append(title)
    rule = "\n" + "=" * 78 + "\n"
    body = ["JustSearch's own code is under the Apache License 2.0. It is made with the work of others. Their names, licences and notices follow.\n\n" + "\n".join(index)]
    body += ["\n".join(names) + "\n" + "-" * 78 + "\n" + text for text, names in texts.items()]
    Path(out).write_text((rule.join(body) + "\n").replace("\n", "\r\n") if "windows" in target else rule.join(body) + "\n", encoding="utf-8")
    print(f"{out}: {len(index)} entries, {len(texts)} texts")


main(*sys.argv[1:])
