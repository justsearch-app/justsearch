"""Real-system check of the recognition routes through the built program (README, "Routes").

Runs `jsr` with the real Tesseract and the real PP-OCRv6 runner on a generated benign
two-page scanned PDF, the supplied picture fixture and a blank page, for `--route cheap` and
the default heavy route, each in a fresh index. It checks: each route starts its own reader
alone, every page's text equals that reader's stored reading, and page marks locate its lines
in the served text; `check` passes; a settled update reads nothing and starts neither reader;
a copy and a move updated without reader flags keep the composition and start no reader; a
missing cheap reader leaves served text unchanged. It needs no network. Build the storetool
and recordtool Cargo examples in the same build profile and target directory as jsr. Usage:

  python3 -I -B crates/jsr/slow/routes_real.py <jsr> <jsr-ocr> <models> <runtime> <tessdata> <work>
"""
import json, os, shutil, struct, subprocess, sys, zlib
from pathlib import Path

jsr, ocr, models, runtime, tessdata, work = (Path(a).resolve() for a in sys.argv[1:7])
examples = jsr.parent / "examples"
storetool, recordtool = (examples / name for name in ("storetool", "recordtool"))
work.mkdir(parents=True, exist_ok=False)
record_file = work / "one.record"
calls = work / "calls.log"
wrap = work / "bin"
wrap.mkdir()
for name, real in (("tesseract", shutil.which("tesseract")), ("jsr-ocr", str(ocr))):
    w = wrap / name
    w.write_text(f'#!/bin/sh\necho "{name} $*" >> "{calls}"\nexec "{real}" "$@"\n')
    w.chmod(0o755)


def cli(*args, check=True):
    p = subprocess.run([str(jsr), *map(str, args)], capture_output=True, timeout=1800)
    if check and p.returncode:
        raise AssertionError((args, p.returncode, p.stderr.decode()[-2000:]))
    return p


def report(*args):
    out = cli(*args).stdout.decode()
    return json.loads(next(l for l in out.splitlines() if l.startswith("report "))[7:])


def places(ix, command="list"):
    return {row["path"]: row for line in cli(command, ix).stdout.splitlines()
            if "path" in (row := json.loads(line))}


def store(ix, command):
    p = subprocess.run([storetool, ix, "reader"], input=command + "\n", text=True,
                       capture_output=True, check=True, timeout=60)
    start, *lines = p.stdout.splitlines()
    assert start.startswith("open ") and all(not line.startswith("error ") for line in lines), p.stdout
    return lines


def record_parts(ix, key):
    line, = store(ix, f"rec-get {key}")
    assert line.startswith("rec "), line
    record_file.write_bytes(b"JSRECS01" + bytes.fromhex(line[4:]))
    out = subprocess.check_output([recordtool, "read", record_file], text=True, timeout=60)
    header, *parts, end = out.splitlines()
    assert header.startswith(f"record 8 {key} ") and end == "end 1", out
    result = {}
    for part in parts:
        tag, name, data = part.split(" ", 2)
        assert tag == "part", out
        result[name] = b"" if data == "-" else bytes.fromhex(data)
    return result


def sources(parts):
    reader, *pages = parts["sources"].decode().splitlines()
    assert reader.startswith("reader "), reader
    result = {}
    for page in pages:
        number, kind, pixels, *route = page.split()
        assert kind == "pixels" and len(route) <= 1, page
        result[int(number)] = (pixels, route[0] if route else None)
    return result


def recognition(ix, row, pixels, form):
    # A recognized record key starts with the file fingerprint, kind, form and pixel hash.
    prefix = bytes.fromhex(row["fingerprint"]) + b"\x0arecognized"
    prefix += struct.pack("<II", form, 32) + bytes.fromhex(pixels)
    key, end = store(ix, f"rec-list {prefix.hex()}")
    assert key.startswith("key ") and end == "end 1", (key, end)
    return record_parts(ix, key[4:])


def page_texts(text, parts):
    marks = [line.split() for line in parts.get("marks", b"").splitlines()]
    result = {}
    for i, (start, kind, *page) in enumerate(marks):
        if kind == b"page":
            end = int(marks[i + 1][0]) if i + 1 < len(marks) else len(text)
            number, = page
            result[int(number)] = text[int(start):end]
    return result


def page_calls():
    if not calls.exists():
        return 0, 0
    lines = calls.read_text().splitlines()
    return (sum(l.startswith("tesseract") and " stdin " in l for l in lines),
            sum(l.startswith("jsr-ocr") for l in lines))


# A benign generated scan: page 1 twelve clean words in four lines, page 2 three words.
from PIL import Image, ImageDraw, ImageFont
font = ImageFont.truetype("DejaVuSans.ttf", 44)
def scan(lines):
    im = Image.new("L", (1240, 1754), 255)
    d = ImageDraw.Draw(im)
    for i, s in enumerate(lines):
        d.text((120, 160 + 90 * i), s, font=font, fill=0)
    return im
pages = [scan(["Garden notes for the spring", "Plant the beans near the", "fence and water them",
               "every morning before noon"]),
         scan(["Pears", "ripen", "late"])]
objs = [b"", b""]
def obj(b):
    objs.append(b if isinstance(b, bytes) else b.encode()); return len(objs)
kids = []
for im in pages:
    data = zlib.compress(im.tobytes())
    img = obj(f"<< /Type /XObject /Subtype /Image /Width {im.width} /Height {im.height} /BitsPerComponent 8 /ColorSpace /DeviceGray /Filter /FlateDecode /Length {len(data)} >>\nstream\n".encode() + data + b"\nendstream")
    body = b"q 595 0 0 842 0 0 cm /Im Do Q"
    content = obj(f"<< /Length {len(body)} >>\nstream\n".encode() + body + b"\nendstream")
    kids.append(obj(f"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /XObject << /Im {img} 0 R >> >> /Contents {content} 0 R >>"))
objs[0] = b"<< /Type /Catalog /Pages 2 0 R >>"
objs[1] = f"<< /Type /Pages /Count {len(kids)} /Kids [{' '.join(f'{k} 0 R' for k in kids)}] >>".encode()
pdf = bytearray(b"%PDF-1.7\n"); offs = []
for i, b in enumerate(objs, 1):
    offs.append(len(pdf)); pdf += f"{i} 0 obj\n".encode() + b + b"\nendobj\n"
x = len(pdf); pdf += f"xref\n0 {len(objs) + 1}\n0000000000 65535 f \n".encode()
for o in offs:
    pdf += f"{o:010d} 00000 n \n".encode()
pdf += f"trailer << /Size {len(objs) + 1} /Root 1 0 R >>\nstartxref\n{x}\n%%EOF\n".encode()

src = work / "src"
src.mkdir()
(src / "notes.pdf").write_bytes(pdf)
fixtures = Path(__file__).resolve().parents[1] / "tests/data/evidence"
shutil.copy(fixtures / "orchard.png", src / "orchard.png")
Image.new("L", (800, 600), 255).save(src / "blank.png")
os.utime(src / "notes.pdf", (1_600_000_000, 1_600_000_000))
for f in src.iterdir():
    os.utime(f, (1_600_000_000, 1_600_000_000))

heavy = ["--models", models, "--runtime", runtime, "--runner", wrap / "jsr-ocr",
         "--recognize-threads", "1"]
cheap = ["--tesseract", wrap / "tesseract", "--tessdata", tessdata, "--language", "eng"]
runs = {"cheap": ["--route", "cheap", *cheap], "heavy": heavy}
results = {}
for route, flags in runs.items():
    ix = work / f"ix-{route}"
    before = page_calls()
    r = report("index", src, ix, *flags)
    after = page_calls()
    rows = places(ix)
    texts = {p: cli("text", ix, src, p).stdout for p in rows}
    cli("check", ix)
    pages = {}
    chosen = {}
    for path, row in rows.items():
        parts = record_parts(ix, row["record"])
        chosen[path] = sources(parts)
        pages[path] = page_texts(texts[path], parts)
        assert texts[path] == parts.get("text", b""), (route, path)
        for number, (pixels, by) in chosen[path].items():
            record = recognition(ix, row, pixels, 2 if by == "first" else 1)
            page = pages[path].get(number, b"")
            assert page == record.get("text", b""), (route, path, number)
            # Each retained line of the chosen reader owns one stored geometry entry.
            lines = page.splitlines()
            assert len(record.get("lines", b"")) == 36 * len(lines), (route, path, number)
            assert all(lines), (route, path, number, lines)
    counts = (after[0] - before[0], after[1] - before[1])
    results[route] = (ix, r, rows, pages, counts, chosen)
    print(route, "report route", r.get("route"), "recognition", r["recognition"]["recognized"],
          "cheap/heavy page calls", counts, "page choices", chosen)

# Cheap only: no heavy reader started and the stored compositions name only first readings.
assert results["cheap"][4][1] == 0, results["cheap"][4]
for path, cheap_pages in results["cheap"][5].items():
    assert all(by == "first" for _, by in cheap_pages.values()), (path, cheap_pages)
    reasons = results["cheap"][2][path]["recognition"]["reasons"]
    assert not any("heavy" in cause for cause in reasons), (path, reasons)
# Heavy: no explicit route, no cheap reader, and no cheap-route tags.
assert results["heavy"][4][0] == 0 and results["heavy"][4][1] >= 1, results["heavy"][4]
assert results["heavy"][1].get("route") is None
assert all(by is None for _, by in results["heavy"][5]["notes.pdf"].values())

# Settled: the same flags read nothing and start no reader.
for route, flags in runs.items():
    ix = results[route][0]
    before = page_calls()
    r = report("update", ix, *flags)
    assert r["readers_run"] == 0 and page_calls() == before, (route, r, page_calls(), before)
print("settled updates: no reading, no reader started")

# A copy and a move, updated with no reader flags at all (the prepared folder): the copy keeps
# the cheap composition byte for byte and no reader starts.
ix = results["cheap"][0]
shutil.copy(src / "notes.pdf", src / "copy.pdf")
(src / "moved").mkdir()
shutil.move(src / "orchard.png", src / "moved" / "orchard.png")
for f in [src / "copy.pdf", src / "moved", src / "moved" / "orchard.png"]:
    os.utime(f, (1_600_000_000, 1_600_000_000))
before = page_calls()
r = report("update", ix)
assert page_calls() == before, (r, page_calls(), before)
rows = places(ix)
copy, orig = rows["copy.pdf"], rows["notes.pdf"]
assert copy["record"] == orig["record"] == results["cheap"][2]["notes.pdf"]["record"]
assert cli("text", ix, src, "copy.pdf").stdout == cli("text", ix, src, "notes.pdf").stdout
assert rows["moved/orchard.png"]["record"] == results["cheap"][2]["orchard.png"]["record"]
r = report("update", ix)
assert r["readers_run"] == 0 and page_calls() == before, r
print("copy and move under a flag-free update: the cheap composition kept, no reader started")
# Undone, so the other indexes (never updated meanwhile) see the folder they were made from.
(src / "copy.pdf").unlink()
shutil.move(src / "moved" / "orchard.png", src / "orchard.png")
(src / "moved").rmdir()
report("update", ix)

# The cheap reader gone: nothing changes.
ix = results["cheap"][0]
def served(ix):
    return {path: row["text"] for path, row in places(ix, "text").items()}


old = served(ix)
r = report("update", ix, "--route", "cheap", "--tesseract", work / "missing", "--tessdata", tessdata, "--language", "eng")
assert r["route"]["effective"] == "none" and served(ix) == old, r
# The pages still wait while the earlier composition serves.
coverage = places(ix)["notes.pdf"]["recognition"]
assert coverage["waiting"] and any("cheap reader unavailable" in cause for cause in coverage["reasons"]), coverage
print("missing cheap reader: the cheap route keeps its text")
