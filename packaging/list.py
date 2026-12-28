#!/usr/bin/env python3
"""list.py <folder with the packages> <version> (--key FILE | --sign COMMAND) [--news FILE] [--public FILE]

Writes version.json and version.json.sig beside the packages of a release: what changed, and name, size and SHA-256
of each package. JustSearch believes and installs only what is named there under the signature of its own key
(crates/update/README.md). FILE holds the private key's 32 bytes in Base64; it is read once and written nowhere.
COMMAND gets the path of what is to be signed instead and says the 64 bytes in Base64. The finished signature is tried against the public key that is built into the programs."""
import argparse
import base64
import hashlib
import json
import os
import shlex
import subprocess
import sys
import tempfile
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
PREFACE = b"JustSearch release list 1\n"
SYSTEMS = {"windows-x64": "*.exe", "ubuntu-amd64": "*.deb"}
# How a bare Ed25519 key is written for openssl.
DER = bytes.fromhex("302a300506032b6570032100")
PRIVATE = bytes.fromhex("302e020100300506032b657004220420")


def fits(public, message, signature):
    """Whether the signature is one of this key over exactly these bytes."""
    with tempfile.TemporaryDirectory() as work:
        work = Path(work)
        for name, data in [("key", DER + public), ("message", message), ("signature", signature)]:
            (work / name).write_bytes(data)
        return subprocess.run(["openssl", "pkeyutl", "-verify", "-pubin", "-keyform", "DER", "-inkey", work / "key", "-rawin",
                               "-in", work / "message", "-sigfile", work / "signature"], capture_output=True).returncode == 0


def signed(key, message):
    """With the key in a file of the memory alone, which is gone with this program."""
    seed = base64.b64decode(key.read_text().strip(), validate=True)
    if len(seed) != 32:
        sys.exit("that file holds no key")
    held = os.memfd_create("key")
    os.write(held, PRIVATE + seed)
    return base64.b64encode(subprocess.run(["openssl", "pkeyutl", "-sign", "-keyform", "DER", "-inkey", f"/proc/self/fd/{held}", "-rawin", "-in", message],
                                           check=True, capture_output=True, pass_fds=[held]).stdout).decode()


def main():
    ask = argparse.ArgumentParser(usage=__doc__)
    ask.add_argument("folder", type=Path)
    ask.add_argument("version")
    how = ask.add_mutually_exclusive_group(required=True)
    how.add_argument("--key", type=Path)
    how.add_argument("--sign")
    ask.add_argument("--news", type=Path, default=REPO / "packaging/news.json")
    ask.add_argument("--public", type=Path, default=REPO / "crates/update/release-key.txt")
    a = ask.parse_args()
    news = json.loads(a.news.read_text(encoding="utf-8"))
    if news["version"] != a.version:
        sys.exit(f"{a.news} is about {news['version']}, not {a.version}")
    public = base64.b64decode(a.public.read_text().strip())
    if len(public) != 32:
        sys.exit(f"{a.public} holds no key")
    files = {}
    for system, pattern in SYSTEMS.items():
        found = sorted(a.folder.glob(pattern))
        if len(found) != 1:
            sys.exit(f"expected one {pattern} in {a.folder}, found {len(found)}")
        with found[0].open("rb") as f:
            files[system] = dict(name=found[0].name, size=found[0].stat().st_size, sha256=hashlib.file_digest(f, "sha256").hexdigest())
    told = json.dumps(news | dict(files=files), ensure_ascii=False, indent=1).encode() + b"\n"
    if len(told) > 16 * 1024:
        sys.exit("version.json is larger than JustSearch reads")
    with tempfile.NamedTemporaryFile() as message:
        message.write(PREFACE + told)
        message.flush()
        said = signed(a.key, message.name) if a.key else subprocess.run(
            [*shlex.split(a.sign), message.name], check=True, capture_output=True, text=True).stdout.strip()
    if not fits(public, PREFACE + told, base64.b64decode(said)):
        sys.exit("the signature doesn't fit the key that is built into JustSearch; nothing was written")
    (a.folder / "version.json").write_bytes(told)
    (a.folder / "version.json.sig").write_text(said + "\n")
    print(f"version.json: {a.version}, " + ", ".join(f"{f['name']} {f['size'] / 1e6:.1f} MB" for f in files.values()))


main()
