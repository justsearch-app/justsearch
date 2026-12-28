#!/usr/bin/env python3
"""build.py <out folder> [--release X.Y.Z] [--dirty] [--target-dir DIR] [--cache DIR] [--sign COMMAND]

Builds the one Windows 11 x64 installer of the committed checkout it stands in and prints the SHA-256 of every
file inside. Without --release it is a test build, named by date and commit. Needs: the Rust toolchain with x86_64-pc-windows-gnu, mingw-w64, 7z, dpkg. Nothing is installed.
What comes from outside is named in inputs.json, fetched once into the cache and used only if its hash fits.

--sign COMMAND signs our five programs, the installer and its uninstaller: the command gets the file as its
last argument and signs it in place. That makes seven signatures."""
import argparse
import hashlib
import json
import os
import re
import shlex
import shutil
import struct
import subprocess
import sys
import tempfile
import urllib.request
from datetime import datetime, timezone
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[1]
TARGET = "x86_64-pc-windows-gnu"
# Public on purpose; it holds the name of the maker's account, which may be a home folder's as well.
FEEDBACK = b"https://feedback.eliasjustus.workers.dev/"
MSVC = ["msvcp140", "msvcp140_1", "vcruntime140", "vcruntime140_1"]


def run(*cmd, **more):
    return subprocess.run([str(c) for c in cmd], check=True, **more)


def release(text):
    if not re.fullmatch(r"(0|[1-9][0-9]*)(\.(0|[1-9][0-9]*)){2}", text) or max(map(int, text.split("."))) > 65535:
        raise argparse.ArgumentTypeError("three numbers up to 65535, such as 1.0.0")
    return text


def git(*args):
    return run("git", "-C", REPO, *args, capture_output=True, text=True).stdout.strip()


def sha(path):
    with open(path, "rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def inputs(cache):
    cache.mkdir(parents=True, exist_ok=True)
    for item in json.loads((HERE / "inputs.json").read_text()):
        path = cache / item["file"]
        if not path.is_file():
            print("fetching", item["url"], flush=True)
            part = path.with_name(path.name + ".part")
            with urllib.request.urlopen(item["url"], timeout=60) as web, part.open("wb") as f:
                shutil.copyfileobj(web, f)
            part.rename(path)
        if sha(path) != item["sha256"]:
            sys.exit(f"{path} is not the file inputs.json names; delete it and look at the source")
    return cache


def knows(files, key, trial, released):
    """Asks the finished programs which key they believe, and whether they can be led to another server."""
    for path in files:
        data = path.read_bytes()
        if released and key.encode() not in data:
            sys.exit(f"{path.name} doesn't hold the key")
        if (b"JUSTSEARCH_UPDATES_ADDRESS" in data) != trial:
            sys.exit(f"{path.name} is {'no ' if trial else ''}trial program")


def programs(target_dir, version, trial):
    """Release programs without this computer's paths, symbols or debug information in them."""
    home = Path.home()
    cargo = Path(os.environ.get("CARGO_HOME") or home / ".cargo")
    # The last rule that fits wins, so the widest comes first.
    flags = [f"--remap-path-prefix={home}=home", f"--remap-path-prefix={cargo}=cargo", f"--remap-path-prefix={REPO}=justsearch"]
    env = dict(os.environ, CARGO_INCREMENTAL="0", CARGO_PROFILE_RELEASE_DEBUG="0", CARGO_PROFILE_RELEASE_STRIP="symbols",
               JUSTSEARCH_BUILD=version,
               CARGO_ENCODED_RUSTFLAGS="\x1f".join(flags))
    if trial:
        env["JUSTSEARCH_TRIAL_KEY"] = trial
    more = ["--features", "trial"] if trial else []
    common = ["cargo", "build", "--offline", "--locked", "--release", "--target", TARGET, "--target-dir"]
    # Apart, so that nothing of the window gets into the programs that read files.
    run(*common, target_dir, "-p", "jsr", "--bin", "jsr", "--bin", "jsr-run", *more, cwd=REPO, env=env)
    run(*common, target_dir, "-p", "jsr", "--features", "letter", "--bin", "letter", *more, cwd=REPO, env=env)
    for name in ["jsr-ocr", "jsr-embed"]:
        run(*common, target_dir / "programs", "--manifest-path", REPO / f"programs/{name}/Cargo.toml", cwd=REPO, env=env)
    return [target_dir / TARGET / "release" / n for n in ["letter.exe", "jsr.exe", "jsr-run.exe"]] + \
           [target_dir / "programs" / TARGET / "release" / n for n in ["jsr-ocr.exe", "jsr-embed.exe"]]


def msvc(package, work):
    """The four runtime files out of Microsoft's own package: cabinets inside a program, and cabinets inside those."""
    data, at, outer = package.read_bytes(), 0, work / "outer"
    outer.mkdir()
    while (at := data.find(b"MSCF\0\0\0\0", at)) >= 0:
        size = struct.unpack_from("<I", data, at + 8)[0]
        if 36 < size <= len(data) - at:
            (work / "part.cab").write_bytes(data[at:at + size])
            subprocess.run(["7z", "x", "-y", f"-o{outer}", work / "part.cab"], capture_output=True)
            at += size
        else:
            at += 4
    for cab in list(outer.iterdir()):
        subprocess.run(["7z", "x", "-y", f"-o{work / 'inner'}", cab], capture_output=True)
    files = {name: work / "inner" / f"{name}.dll_amd64" for name in MSVC}
    for name, path in files.items():
        if not path.is_file():
            sys.exit(f"{name}.dll is not in Microsoft's package")
    return files


def imports(exe):
    text = run("x86_64-w64-mingw32-objdump", "-p", exe, capture_output=True, text=True).stdout
    return {line.split()[-1].lower() for line in text.splitlines() if "DLL Name:" in line}


def main():
    ask = argparse.ArgumentParser(usage=__doc__)
    ask.add_argument("out", type=Path)
    ask.add_argument("--release", type=release)
    ask.add_argument("--trial-key", help="for trying updates out: this key is believed instead, and the version says trial")
    ask.add_argument("--dirty", action="store_true")
    ask.add_argument("--target-dir", type=Path, default=REPO / "target/package")
    ask.add_argument("--cache", type=Path, default=Path.home() / ".cache/justsearch-packaging")
    ask.add_argument("--sign")
    a = ask.parse_args()
    if a.release and a.dirty:
        sys.exit("a release is built from committed files")
    # What JustSearch reads at whoever wants to be told of new versions; it lies beside the packages of a release.
    if a.release and not a.trial_key and json.loads((REPO / "packaging/news.json").read_text(encoding="utf-8"))["version"] != a.release:
        sys.exit(f"packaging/news.json is not about {a.release}")
    key = a.trial_key or (REPO / "crates/update/release-key.txt").read_text().strip()
    if a.trial_key and not a.release:
        sys.exit("a trial needs a number: --release")
    if a.release and not key:
        sys.exit("crates/update/release-key.txt is empty: this release could never update itself")
    changed = git("status", "--porcelain")
    if changed and not a.dirty:
        sys.exit("uncommitted files; commit them or say --dirty:\n" + changed)
    commit = git("rev-parse", "--short=8", "HEAD") + ("-dirty" if changed else "")
    day = f"{datetime.now(timezone.utc):%Y-%m-%d}"
    # What a feedback note names, and what people see.
    version, shown = (f"{a.release} {'trial ' if a.trial_key else ''}{commit}", a.release + (' trial' if a.trial_key else '')) if a.release else (f"test {day} {commit}",) * 2
    out = a.out.resolve()
    out.mkdir(parents=True, exist_ok=True)
    cache = inputs(a.cache.resolve())
    built = programs(a.target_dir.resolve(), version, a.trial_key)
    knows(built[:2], key, bool(a.trial_key), bool(a.release))
    with tempfile.TemporaryDirectory(prefix="justsearch-package-") as work:
        work = Path(work)
        app = work / "app"
        app.mkdir()
        for path in built:
            shutil.copyfile(path, app / path.name)
        shutil.copyfile(next((REPO / "vendor").glob("webview2-com-sys-*/x64/WebView2Loader.dll")), app / "WebView2Loader.dll")
        shutil.copyfile(REPO / "packaging/justsearch.ico", app / "justsearch.ico")
        onnx = work / "onnx"
        run("7z", "e", "-y", f"-o{onnx}", cache / "onnxruntime-win-x64-1.31.1.zip", "*/lib/onnxruntime.dll", "*/lib/onnxruntime_providers_shared.dll",
            "*/LICENSE", "*/ThirdPartyNotices.txt", stdout=subprocess.DEVNULL)
        for name in ["onnxruntime.dll", "onnxruntime_providers_shared.dll"]:
            shutil.copyfile(onnx / name, app / name)
        (work / "vc").mkdir()
        for name, path in msvc(cache / "vc_redist.x64.exe", work / "vc").items():
            shutil.copyfile(path, app / f"{name}.dll")
        nsis = work / "nsis"
        for deb in cache.glob("nsis*.deb"):
            run("dpkg", "-x", deb, nsis)
        fonts = REPO / "crates/jsr/src/bin/letter/fonts"
        docs = Path(run("rustc", "--print", "sysroot", capture_output=True, text=True).stdout.strip()) / "share/doc/rust"
        run(sys.executable, "-B", REPO / "packaging/notices.py", TARGET, app / "LICENCES.txt",
            f"ONNX Runtime 1.31.1: MIT={onnx / 'LICENSE'}", f"ONNX Runtime 1.31.1, third-party notices={onnx / 'ThirdPartyNotices.txt'}",
            f"Microsoft Visual C++ runtime 14.44 (msvcp140, msvcp140_1, vcruntime140, vcruntime140_1)={REPO / 'packaging/licences/visual-cpp.txt'}",
            f"Microsoft Edge WebView2 loader={REPO / 'packaging/licences/webview2.txt'}",
            f"Inter typeface: OFL-1.1={fonts / 'Inter-LICENSE'}", f"IBM Plex typeface: OFL-1.1={fonts / 'Plex-LICENSE'}",
            f"Signs of the assistants (LobeHub Icons): MIT={fonts / 'Logos-LICENSE'}",
            f"PaddleX text recognition steps: Apache-2.0={REPO / 'crates/recognize/LICENSE-PADDLEX'}",
            f"Rust standard library: MIT={docs / 'licenses/MIT.txt'}", f"Rust standard library: Apache-2.0={docs / 'licenses/Apache-2.0.txt'}",
            "mingw-w64 runtime=/usr/share/doc/mingw-w64-common/copyright", f"NSIS installer=" + str(nsis / "usr/share/doc/nsis/copyright"))
        shutil.copyfile(HERE / "README.html", app / "README.html")
        # A program that needs a file nobody ships would only fail on the tester's computer.
        shipped = {p.name.lower() for p in app.iterdir()}
        for exe in app.glob("*.exe"):
            data = exe.read_bytes().replace(FEEDBACK, b" ")
            for private in {str(Path.home()), Path.home().name, "/".join(REPO.parts[-2:])}:
                if private.encode() in data or private.encode("utf-16-le") in data:
                    sys.exit(f"{exe.name} holds a path of this computer")
            for dll in imports(exe) | imports(app / "onnxruntime.dll"):
                if any(dll.startswith(p) for p in ("msvcp", "vcruntime", "webview2", "lib", "onnx")) and dll not in shipped:
                    sys.exit(f"{exe.name} needs {dll}, which is not shipped")
            # The editions of Windows without media parts have to start it too.
            if media := [dll for dll in imports(exe) if dll.startswith("mf")]:
                sys.exit(f"{exe.name} needs {', '.join(sorted(media))} to start, which not every Windows has")
            # They read files without the person's rights, and so cannot open a library that lies beside them.
            if exe.name in ("jsr.exe", "jsr-run.exe") and (beside := imports(exe) & shipped):
                sys.exit(f"{exe.name} needs {', '.join(sorted(beside))}, which a reader without rights cannot open")
        # After the look for private names: a signature holds the signer's.
        if a.sign:
            for path in built:
                run(*shlex.split(a.sign), app / path.name)
        files = sorted(app.iterdir(), key=lambda p: p.name.lower())
        (app / "programs.txt").write_text("".join(f"{sha(p)}  {p.name}\n" for p in files), newline="\n")
        size = sum(p.stat().st_size for p in files)
        name = f"JustSearch-{a.release or f'test-{day}-{commit}'}-x64-setup.exe"
        define = dict(APP=app, OUT=out / name, VERSION=shown, NUMBER=f"{a.release or '0.0.0'}.0", SIZE_KB=size // 1024, SIZE_MB=round(size / 1e6), ICON=REPO / "packaging/justsearch.ico", SIDE=HERE / "side.bmp")
        if a.sign:
            define["SIGN"] = a.sign
        run(nsis / "usr/bin/makensis", "-V2", "-WX", "-NOCD", *[f"-D{k}={v}" for k, v in define.items()], HERE / "installer.nsi",
            env=dict(os.environ, NSISDIR=str(nsis / "usr/share/nsis")))
        print((app / "programs.txt").read_text(), end="")
    print(f"{sha(out / name)}  {name}  {(out / name).stat().st_size / 1e6:.1f} MB, {version}, {'signed' if a.sign else 'unsigned'}")


main()
