#!/usr/bin/env python3
"""build.py <out folder> [--release X.Y.Z [--trial-key TEXT]] [--dirty] [--cache DIR]

Builds the one Ubuntu package (amd64, 24.04 and newer) of the committed checkout it stands in and prints the
SHA-256 of every file inside. The programs are compiled against Ubuntu 24.04's own libraries, whatever this
computer runs: its packages are fetched with apt, checked against Ubuntu's signature, unpacked into the cache
and used without network. Nothing is installed. Needs: apt, dpkg-deb, bwrap, objdump and the Rust toolchain.
Without --release it is a test build, named by date and commit. What else comes from outside is named in inputs.json and used only if its hash fits."""
import argparse
import hashlib
import json
import os
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import urllib.request
import zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[1]
NAME = "justsearch-desktop"
GLIBC = (2, 39)
# Public on purpose; it holds the name of the maker's account, which may be a home folder's as well.
FEEDBACK = b"https://feedback.eliasjustus.workers.dev/"
# Works as root and stands outside the programs' folder, whose processes end when the package changes.
RENEW = "justsearch-renew"
PROGRAMS = ["letter", "jsr", "jsr-run", "jsr-ocr", "jsr-embed"]
BASE = ("base-files bash coreutils dash gcc libc6-dev libgtk-3-dev libwebkit2gtk-4.1-dev").split()
# What the programs start as a tool: curl fetches models and newer versions, pkexec asks the password to install one,
# xdg-utils opens a found file.
TOOLS = ["curl", "pkexec", "xdg-utils"]
# What opens iPhone photos, videos, WMA and AMR recordings and plays sound, each shut in by the first.
MEDIA = ["bubblewrap", "ffmpeg", "heif-thumbnailer", "libheif-plugin-libde265"]
SOURCES = "".join(f"deb [arch=amd64 signed-by=/usr/share/keyrings/ubuntu-archive-keyring.gpg] "
                  f"http://archive.ubuntu.com/ubuntu {part} main universe\n" for part in ("noble", "noble-updates"))


def run(*cmd, **more):
    return subprocess.run([str(c) for c in cmd], check=True, **more)


def release(text):
    if not re.fullmatch(r"(0|[1-9][0-9]*)(\.(0|[1-9][0-9]*)){2}", text) or max(map(int, text.split("."))) > 65535:
        raise argparse.ArgumentTypeError("three numbers up to 65535, such as 1.0.0")
    return text


def said(*cmd, **more):
    return run(*cmd, capture_output=True, text=True, **more).stdout


def sha(path):
    with open(path, "rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def inputs(cache):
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


def base(cache):
    """Ubuntu 24.04 unpacked in a folder, and which package each of its libraries belongs to."""
    key = hashlib.sha256((SOURCES + " ".join(BASE)).encode()).hexdigest()[:12]
    done = cache / f"noble-{key}"
    if done.is_dir():
        return done
    work = cache / f"noble-{key}.part"
    shutil.rmtree(work, ignore_errors=True)
    apt = work / "apt"
    for folder in ["state/lists/partial", "cache/archives/partial", "etc/preferences.d", "etc/apt.conf.d"]:
        (apt / folder).mkdir(parents=True)
    (apt / "state/status").touch()
    (apt / "etc/sources.list").write_text(SOURCES)
    (apt / "apt.conf").write_text(f"""Dir::State "{apt}/state"; Dir::State::status "{apt}/state/status"; Dir::Cache "{apt}/cache";
Dir::Etc "{apt}/etc"; Dir::Etc::sourcelist "{apt}/etc/sources.list"; Dir::Etc::sourceparts "-"; Dir::Log "{apt}";
APT::Architecture "amd64"; APT::Architectures {{ "amd64"; }}; APT::Install-Recommends "false"; APT::Sandbox::User "";
Debug::NoLocking "true"; Acquire::Languages "none"; Acquire::http::User-Agent "Debian APT";
""")
    env = dict(os.environ, APT_CONFIG=str(apt / "apt.conf"), LC_ALL="C")
    print("fetching Ubuntu 24.04's packages, once", flush=True)
    run("apt-get", "-qq", "update", env=env)
    run("apt-get", "-qq", "-y", "-d", "install", *BASE, env=env, stdout=subprocess.DEVNULL)
    root, owners = work / "root", {}
    root.mkdir()
    debs = sorted((apt / "cache/archives").glob("*.deb"), key=lambda p: (not p.name.startswith("base-files"), p.name))
    for deb in debs:
        package = said("dpkg-deb", "-f", deb, "Package").strip()
        tar = subprocess.Popen(["dpkg-deb", "--fsys-tarfile", str(deb)], stdout=subprocess.PIPE)
        names = said("tar", "-xv", "-C", root, "--no-same-owner", "--keep-directory-symlink", stdin=tar.stdout)
        if tar.wait():
            sys.exit(f"cannot unpack {deb.name}")
        owners.update({line.rsplit("/", 1)[1]: package for line in names.splitlines() if ".so" in line.rsplit("/", 1)[-1]})
    for link, to in [("usr/bin/cc", "gcc"), ("usr/bin/sh", "dash")]:
        if not (root / link).exists():
            (root / link).symlink_to(to)
    for folder in ["proc", "dev", "tmp", "home", "run"]:
        (root / folder).mkdir(exist_ok=True)
    (work / "owners.json").write_text(json.dumps(owners))
    shutil.rmtree(apt)
    work.rename(done)
    return done


def programs(root, target, version, trial):
    """Release programs without this computer's paths, symbols or debug information in them."""
    cargo = Path(os.environ.get("CARGO_HOME") or Path.home() / ".cargo")
    rustup = Path(os.environ.get("RUSTUP_HOME") or Path.home() / ".rustup")
    target.mkdir(parents=True, exist_ok=True)
    env = dict(HOME="/home/b", PATH="/home/b/.cargo/bin:/usr/bin", LANG="C.UTF-8", CARGO_HOME="/home/b/.cargo", RUSTUP_HOME="/home/b/.rustup",
               CARGO_TARGET_DIR="/home/out", CARGO_INCREMENTAL="0", CARGO_PROFILE_RELEASE_DEBUG="0", CARGO_PROFILE_RELEASE_STRIP="symbols",
               JUSTSEARCH_BUILD=version, CARGO_ENCODED_RUSTFLAGS="\x1f".join(
                   ["--remap-path-prefix=/home/justsearch=justsearch", "--remap-path-prefix=/home/b=home"]))
    box = ["bwrap", "--unshare-all", "--die-with-parent", "--ro-bind", root, "/", "--dev", "/dev", "--proc", "/proc", "--tmpfs", "/tmp",
           "--tmpfs", "/run", "--tmpfs", "/home", "--ro-bind", cargo, "/home/b/.cargo", "--ro-bind", rustup, "/home/b/.rustup",
           "--ro-bind", REPO, "/home/justsearch", "--bind", target, "/home/out", "--chdir", "/home/justsearch", "--clearenv"]
    if trial:
        env["JUSTSEARCH_TRIAL_KEY"] = trial
    more = ["--features", "trial"] if trial else []
    for key, value in env.items():
        box += ["--setenv", key, value]
    common = ["cargo", "build", "--offline", "--locked", "--release"]
    # Apart, so that nothing of the window gets into the programs that read files.
    run(*box, *common, "-p", "jsr", "--bin", "jsr", "--bin", "jsr-run", *more)
    run(*box, *common, "-p", "jsr", "--features", "letter", "--bin", "letter", *more)
    run(*box, *common, "-p", "jsr-update", "--bin", RENEW, *more)
    for name in ["jsr-ocr", "jsr-embed"]:
        run(*box, *common, "--target-dir", "/home/out/programs", "--manifest-path", f"programs/{name}/Cargo.toml")
    return [target / "release" / n for n in PROGRAMS[:3]] + [target / "programs/release" / n for n in PROGRAMS[3:]]


def depends(files, root):
    """The packages that hold what the programs load; stops at a library version newer than Ubuntu 24.04's."""
    owners, found, newest = json.loads((root / "owners.json").read_text()), set(), (2, 17)
    for path in files:
        for line in said("objdump", "-p", path).splitlines():
            if "NEEDED" in line:
                library = line.split()[1]
                if library not in owners:
                    sys.exit(f"{path.name} needs {library}, which no package here holds")
                found.add(owners[library])
        for version in re.findall(r"GLIBC_(\d+)\.(\d+)", said("objdump", "-T", path)):
            newest = max(newest, tuple(map(int, version)))
            if newest > GLIBC:
                sys.exit(f"{path.name} asks for glibc {newest}, newer than Ubuntu 24.04's {GLIBC}")
    found = {p for p in found if p != "libc6"}
    return ", ".join([f"libc6 (>= {newest[0]}.{newest[1]})", *sorted(found), *TOOLS])


def icons(ico, share):
    """The drawn icon holds one PNG for each size; a package wants them as files."""
    data = ico.read_bytes()
    for i in range(struct.unpack_from("<H", data, 4)[0]):
        side, size, at = data[6 + 16 * i] or 256, *struct.unpack_from("<II", data, 14 + 16 * i)
        if side in (16, 24, 32, 48, 64, 128, 256):
            if not data[at:].startswith(b"\x89PNG"):
                sys.exit(f"the icon's size {side} is not a PNG")
            out = share / f"icons/hicolor/{side}x{side}/apps/{NAME}.png"
            out.parent.mkdir(parents=True)
            out.write_bytes(data[at:at + size])


def knows(files, key, trial, released):
    """Asks the finished programs which key they believe, and whether they can be led to another server."""
    for path in files:
        data = path.read_bytes()
        if released and key.encode() not in data:
            sys.exit(f"{path.name} doesn't hold the key")
        if path.name != RENEW and (b"JUSTSEARCH_UPDATES_ADDRESS" in data) != trial:
            sys.exit(f"{path.name} is {'no ' if trial else ''}trial program")


def main():
    ask = argparse.ArgumentParser(usage=__doc__)
    ask.add_argument("out", type=Path)
    ask.add_argument("--release", type=release)
    ask.add_argument("--trial-key", help="for trying updates out: this key is believed instead, and the version says trial")
    ask.add_argument("--dirty", action="store_true")
    ask.add_argument("--target-dir", type=Path, default=REPO / "target/package-linux")
    ask.add_argument("--cache", type=Path, default=Path.home() / ".cache/justsearch-packaging")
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
    changed = said("git", "-C", REPO, "status", "--porcelain").strip()
    if changed and not a.dirty:
        sys.exit("uncommitted files; commit them or say --dirty:\n" + changed)
    stamp, commit = said("git", "-C", REPO, "log", "-1", "--format=%ct %h", "--abbrev=8", env=dict(os.environ)).split()
    day = said("date", "-u", "-d", f"@{stamp}", "+%Y-%m-%d %Y%m%d.%H%M%S").split()
    if changed:
        commit += "-dirty"
    version, number = f"test {day[0]} {commit}", f"0~test{day[1]}+{commit.replace('-', '.')}"
    if a.release:  # apt counts it as newer than every 0~test
        version, number = f"{a.release} {'trial ' if a.trial_key else ''}{commit}", a.release
    os.environ["SOURCE_DATE_EPOCH"] = stamp
    os.umask(0o022)
    a.cache.mkdir(parents=True, exist_ok=True)
    cache = a.cache.resolve()
    inputs(cache)
    ubuntu = base(cache)
    built = programs(ubuntu / "root", a.target_dir.resolve(), version, a.trial_key)
    renew = a.target_dir.resolve() / "release" / RENEW
    knows(built[:2] + [renew], key, bool(a.trial_key), bool(a.release))
    out = a.out.resolve()
    out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="justsearch-package-") as work:
        work = Path(work)
        tree = work / "tree"
        app, share, control = tree / "usr/lib" / NAME, tree / "usr/share", tree / "DEBIAN"
        for folder in [app, share / "applications", share / "doc" / NAME, control, tree / "usr/bin"]:
            folder.mkdir(parents=True)
        for path in built:
            shutil.copyfile(path, app / path.name)
        wheel = zipfile.ZipFile(next(cache.glob("onnxruntime-*manylinux*.whl")))
        for inside, to in [("onnxruntime/capi/libonnxruntime.so.1.31.1", app / "libonnxruntime.so.1.31.1"),
                           ("onnxruntime/LICENSE", work / "ONNX"), ("onnxruntime/ThirdPartyNotices.txt", work / "ONNX-others")]:
            to.write_bytes(wheel.read(inside))
        fonts = REPO / "crates/jsr/src/bin/letter/fonts"
        docs = Path(said("rustc", "--print", "sysroot").strip()) / "share/doc/rust"
        run(sys.executable, "-B", REPO / "packaging/notices.py", "x86_64-unknown-linux-gnu", share / "doc" / NAME / "copyright",
            f"ONNX Runtime 1.31.1: MIT={work / 'ONNX'}", f"ONNX Runtime 1.31.1, third-party notices={work / 'ONNX-others'}",
            f"Inter typeface: OFL-1.1={fonts / 'Inter-LICENSE'}", f"IBM Plex typeface: OFL-1.1={fonts / 'Plex-LICENSE'}",
            f"Signs of the assistants (LobeHub Icons): MIT={fonts / 'Logos-LICENSE'}",
            f"PaddleX text recognition steps: Apache-2.0={REPO / 'crates/recognize/LICENSE-PADDLEX'}",
            f"Rust standard library: MIT={docs / 'licenses/MIT.txt'}", f"Rust standard library: Apache-2.0={docs / 'licenses/Apache-2.0.txt'}")
        for path, to in [(renew, tree / "usr/libexec"), (HERE / "app.justsearch.renew.policy", share / "polkit-1/actions")]:
            to.mkdir(parents=True)
            shutil.copyfile(path, to / path.name)
        (tree / "usr/libexec" / RENEW).chmod(0o755)
        files = sorted(app.iterdir())
        for path in files:
            data = path.read_bytes().replace(FEEDBACK, b" ")
            for private in {str(Path.home()), Path.home().name, str(REPO)}:
                if path.name in PROGRAMS and private.encode() in data:
                    sys.exit(f"{path.name} holds a path of this computer")
        needs = depends([*files, renew], ubuntu)
        (app / "programs.txt").write_text("".join(f"{sha(p)}  {p.name}\n" for p in files))
        shutil.copyfile(HERE / f"{NAME}.desktop", share / f"applications/{NAME}.desktop")
        icons(REPO / "packaging/justsearch.ico", share)
        (tree / "usr/bin/jsr").symlink_to(f"../lib/{NAME}/jsr")
        size = sum(p.stat().st_size for p in tree.rglob("*") if p.is_file() and not p.is_symlink()) // 1024
        (control / "control").write_text(f"""Package: {NAME}
Version: {number}
Architecture: amd64
Maintainer: JustSearch Contributors <justsearch@invalid>
Homepage: https://github.com/justsearch-app/justsearch
Bugs: https://github.com/justsearch-app/justsearch/issues
Section: utils
Priority: optional
Installed-Size: {size}
Depends: {needs}
Recommends: {", ".join(MEDIA)}
Description: find your own files by words inside them
 Searches the text of documents, scans and pictures in the folders you choose.
 Your files stay on this computer.{"" if a.release else " Test build."}
""")
        rule = tree / "etc/apparmor.d" / NAME
        rule.parent.mkdir(parents=True)
        shutil.copyfile(HERE / "apparmor", rule)
        (control / "conffiles").write_text(f"/etc/apparmor.d/{NAME}\n")
        inside = sorted(p for p in tree.rglob("*") if p.is_file() and not p.is_symlink() and control not in p.parents)
        (control / "md5sums").write_text("".join(f"{hashlib.md5(p.read_bytes()).hexdigest()}  {p.relative_to(tree)}\n" for p in inside))
        for script in ["prerm", "postinst", "postrm"]:
            shutil.copyfile(HERE / "stop.sh", control / script)
            (control / script).chmod(0o755)
        for path in app.iterdir():
            path.chmod(0o755 if path.name in PROGRAMS else 0o644)
        package = out / f"{NAME}_{number}_amd64.deb"
        run("dpkg-deb", "--root-owner-group", "-Zxz", "--build", tree, package, stdout=subprocess.DEVNULL)
        print("".join(f"{sha(p)}  /{p.relative_to(tree)}\n" for p in inside), end="")
    print(f"needs: {needs}")
    print(f"{sha(package)}  {package.name}  {package.stat().st_size / 1e6:.1f} MB, {version}")


main()
