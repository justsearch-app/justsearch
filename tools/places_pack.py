#!/usr/bin/env python3
"""Builds crates/places/data from public sources: `python3 tools/places_pack.py <source folder> <out>`.

The source folder holds GeoNames cities1000.zip, alternateNamesV2.zip, admin1CodesASCII.txt and
countryInfo.txt (CC BY 4.0), CLDR territories.json as country-<language>.json (Unicode licence) and
the unpacked Natural Earth 10m lakes, marine and region polygons (public domain) under x/.
Everything is worked out here, so that the program needs no polygon: each settlement names its
larger city, its region, its country and the islands, lakes, seas and mountains it lies at.
"""
import collections, io, json, math, struct, sys, unicodedata, zipfile, zlib
from pathlib import Path

import numpy as np

SRC, OUT = Path(sys.argv[1]), Path(sys.argv[2])
LANGS = ["de", "en", "fr", "es", "it", "nl", "pt", "pl"]
BLOCK = 2048

# ---- polygons


def dbf(path):
    b = path.read_bytes()
    n, head, row = struct.unpack("<IHH", b[4:12])
    fields, o = [], 32
    while b[o] != 13:
        fields.append((b[o : o + 11].split(b"\0")[0].decode().lower(), b[o + 16]))
        o += 32
    for i in range(n):
        q, d = head + i * row + 1, {}
        for name, size in fields:
            d[name] = b[q : q + size].decode("utf-8", "replace").strip(" \0")
            q += size
        yield d


def shp(path):
    b, o = path.read_bytes(), 100
    while o < len(b):
        size = struct.unpack(">I", b[o + 4 : o + 8])[0] * 2
        c = b[o + 8 : o + 8 + size]
        o += 8 + size
        if struct.unpack("<I", c[:4])[0] != 5:
            yield []
            continue
        parts, points = struct.unpack("<II", c[36:44])
        starts = [*struct.unpack(f"<{parts}I", c[44 : 44 + 4 * parts]), points]
        xy = np.frombuffer(c, "<f8", 2 * points, 44 + 4 * parts).reshape(-1, 2)
        yield [xy[a:z] for a, z in zip(starts, starts[1:])]


def layer(name):
    base = SRC / "x" / name / name
    return zip(dbf(base.with_suffix(".dbf")), shp(base.with_suffix(".shp")))


def touches(rings, lat, lon, km):
    """Which of the points lie inside the rings, or within `km` of their edge."""
    every = np.concatenate(rings)
    pad = km / 111.2
    near = np.flatnonzero(
        (lat >= every[:, 1].min() - pad) & (lat <= every[:, 1].max() + pad)
        & (lon >= every[:, 0].min() - 3 * pad) & (lon <= every[:, 0].max() + 3 * pad)
    )
    hit = np.zeros(len(near), bool)
    for start in range(0, len(near), 400):
        part = near[start : start + 400]
        y, x = lat[part][:, None], lon[part][:, None]
        inside = np.zeros(len(part), bool)
        close = np.zeros(len(part), bool)
        scale = np.cos(np.radians(y))
        for ring in rings:
            x0, y0, x1, y1 = ring[:-1, 0], ring[:-1, 1], ring[1:, 0], ring[1:, 1]
            with np.errstate(divide="ignore", invalid="ignore"):
                cross = ((y0 > y) != (y1 > y)) & (x < (x1 - x0) * (y - y0) / (y1 - y0) + x0)
            inside ^= cross.sum(1) % 2 == 1
            if km:
                ax, ay = (x0 - x) * scale, y0 - y
                dx, dy = (x1 - x0) * scale, np.broadcast_to(y1 - y0, ax.shape)
                t = np.clip(-(ax * dx + ay * dy) / np.maximum(dx * dx + dy * dy, 1e-18), 0, 1)
                close |= (np.hypot(ax + t * dx, ay + t * dy).min(1) * 111.2) <= km
        hit[start : start + 400] = inside | close
    return near[hit]


# ---- names


def fold(name):
    return "".join(c for c in unicodedata.normalize("NFKD", name.casefold()) if not unicodedata.combining(c))


def clean(names):
    seen, out = set(), []
    for name in names:
        name = " ".join(unicodedata.normalize("NFC", name).replace("|", " ").replace(";", " ").split())
        key = fold(name)
        if name and len(name.encode()) <= 80 and key not in seen:
            seen.add(key)
            out.append(name)
    return out


places = {}
with zipfile.ZipFile(SRC / "cities1000.zip") as z:
    for line in io.TextIOWrapper(z.open("cities1000.txt"), encoding="utf-8"):
        a = line.rstrip("\n").split("\t")
        # Abandoned, historical and destroyed places are no answer to "where was this".
        if a[7] in ("PPLH", "PPLQ", "PPLW"):
            continue
        places[int(a[0])] = dict(
            lat=float(a[4]), lon=float(a[5]), code=a[7], cc=a[8], admin=f"{a[8]}.{a[10]}",
            pop=int(a[14] or 0), names=[a[1], a[2]], other=collections.defaultdict(list),
        )
admins = {}
for line in (SRC / "admin1CodesASCII.txt").read_text().splitlines():
    code, name, plain, key = line.split("\t")
    admins[int(key)] = dict(code=code, names=[name, plain], other=collections.defaultdict(list))
official = {}
for line in (SRC / "countryInfo.txt").read_text().splitlines():
    if line and line[0] != "#":
        a = line.split("\t")
        official[a[0]] = list(dict.fromkeys(x.split("-")[0].casefold() for x in a[15].split(",") if x))[:3]


def languages(key):
    own = official.get(places[key]["cc"] if key in places else admins[key]["code"].split(".")[0], [])
    many = key in admins or places[key]["pop"] >= 40_000
    return list(dict.fromkeys(["en", "de", *own, *(LANGS if many else [])]))


wanted = {key: set(languages(key)) for key in [*places, *admins]}
with zipfile.ZipFile(SRC / "alternateNamesV2.zip") as z:
    for line in io.TextIOWrapper(z.open("alternateNamesV2.txt"), encoding="utf-8"):
        a = line.rstrip("\n").split("\t")
        if len(a) < 4 or not a[2] or not a[3]:
            continue
        a += [""] * (8 - len(a))
        key = int(a[1])
        # Colloquial and historic names stay out.
        if a[2] not in wanted.get(key, ()) or a[6] == "1" or a[7] == "1":
            continue
        rank = (a[4] != "1", a[5] == "1", len(a[3]))
        (places.get(key) or admins[key])["other"][a[2]].append((rank, a[3]))


def names(key):
    p = places.get(key) or admins[key]
    chosen = []
    for lang in languages(key):
        # Two that differ in more than their marks: "Québec", "Quebec", "Quebec City".
        chosen += list({fold(n): n for _, n in reversed(sorted(p["other"].get(lang, [])))}.values())[::-1][:2]
    # The first name is the one shown.
    return clean([*p["names"], *chosen])


ids = sorted(places)
lat = np.array([places[k]["lat"] for k in ids])
lon = np.array([places[k]["lon"] for k in ids])
pop = np.array([places[k]["pop"] for k in ids])
cc = np.array([places[k]["cc"] for k in ids])

# ---- the larger city a suburb belongs to

city = {}
best = np.full(len(ids), 9.0)
owner = np.full(len(ids), -1)
code = np.array([places[k]["code"] for k in ids])
for i in np.flatnonzero((pop >= 80_000) & (code != "PPLX")):
    reach = min(35.0, max(4.0, 0.012 * math.sqrt(pop[i])))
    near = np.flatnonzero((np.abs(lat - lat[i]) < reach / 111) & (cc == cc[i]))
    d = np.hypot((lon[near] - lon[i]) * math.cos(math.radians(lat[i])), lat[near] - lat[i]) * 111.2 / reach
    take = (d <= 1) & (d < best[near]) & (pop[near] * 2 < pop[i]) & (near != i)
    best[near[take]], owner[near[take]] = d[take], i

# A quarter that the source calls a town of its own ("Baixa" in Lisbon) is shown by its city's name as
# well: near the city's middle, far smaller, and the seat of nothing.
quarter = (code == "PPLX") | (
    (owner >= 0) & (best <= 0.75) & ~np.char.startswith(code, "PPLA") & (code != "PPLC") & (pop * 8 < pop[owner]))

# ---- islands, lakes, seas, mountains

areas, at = [], [set() for _ in ids]


def area(names_, found):
    names_ = clean(names_)
    if names_ and len(found):
        areas.append(names_)
        for i in found:
            at[i].add(len(areas) - 1)


def spoken(row):
    return [row.get(k, "") for k in ("name_en", "name", "namealt", *(f"name_{x}" for x in LANGS))]


REGIONS = {"Island": 1, "Island group": 1, "Range/mtn": 0, "Peninsula": 0, "Pen/cape": 0, "Coast": 0,
           "Valley": 0, "Gorge": 0, "Foothills": 0, "Geoarea": 0, "Delta": 0, "Lake": 3}
for row, rings in layer("ne_10m_geography_regions_polys"):
    if row["featurecla"] in REGIONS and rings:
        area(spoken(row), touches(rings, lat, lon, REGIONS[row["featurecla"]]))
for name in ("ne_10m_lakes", "ne_10m_lakes_europe"):
    for row, rings in layer(name):
        if row["name"] and rings:
            area(spoken(row), touches(rings, lat, lon, 4))
MEDITERRANEAN = {"Adriatic Sea", "Aegean Sea", "Ionian Sea", "Tyrrhenian Sea", "Ligurian Sea", "Balearic Sea",
                 "Alboran Sea", "Sea of Crete", "Golfe du Lion", "Mediterranean Sea"}
BALTIC = {"Baltic Sea", "Gulf of Bothnia", "Gulf of Finland", "Gulf of Riga", "Gulf of Gdańsk", "Kattegat"}
together = {"med": set(), "baltic": set(), "atlantic": set(), "pacific": set()}
for row, rings in layer("ne_10m_geography_marine_polys"):
    if not rings or row["featurecla"] in ("generic", "reef", "river"):
        continue
    english = row["name_en"] or row["name"]
    found = touches(rings, lat, lon, 8)
    for group, member in (
        ("med", english in MEDITERRANEAN or row["name"] in MEDITERRANEAN),
        ("baltic", english in BALTIC or row["name"] in BALTIC),
        ("atlantic", "Atlantic" in english), ("pacific", "Pacific" in english),
    ):
        if member:
            together[group] |= set(found.tolist())
    if english not in ("Mediterranean Sea", "Baltic Sea") and "Atlantic" not in english and "Pacific" not in english:
        area(spoken(row), found)
area(["Mediterranean Sea", "Mediterranean", "Mittelmeer", "Méditerranée", "Mediterráneo", "Mediterraneo",
      "Middellandse Zee", "Mediterrâneo", "Morze Śródziemne"], together["med"])
area(["Baltic Sea", "Baltic", "Ostsee", "mer Baltique", "mar Báltico", "mar Baltico", "Oostzee", "Bałtyk"],
     together["baltic"])
area(["Atlantic Ocean", "Atlantic", "Atlantik", "Atlantique", "Atlántico", "Atlantico", "Atlantische Oceaan",
      "Atlântico", "Atlantyk"], together["atlantic"])
area(["Pacific Ocean", "Pacific", "Pazifik", "Pacifique", "Pacífico", "Pacifico", "Pacyfik"], together["pacific"])
# Places people name that the public map lacks, as boxes: south, west, north, east.
BOXES = [
    (["Sylt"], 54.73, 8.25, 55.06, 8.48), (["Föhr"], 54.67, 8.38, 54.77, 8.62), (["Amrum"], 54.61, 8.28, 54.70, 8.40),
    (["Borkum"], 53.55, 6.62, 53.63, 6.80), (["Juist"], 53.66, 6.92, 53.70, 7.11), (["Norderney"], 53.68, 7.10, 53.73, 7.31),
    (["Langeoog"], 53.71, 7.44, 53.77, 7.60), (["Spiekeroog"], 53.74, 7.62, 53.80, 7.83), (["Wangerooge"], 53.76, 7.83, 53.81, 7.97),
    (["Fehmarn"], 54.39, 10.99, 54.55, 11.33), (["Rügen", "Rugen"], 54.21, 13.10, 54.69, 13.78), (["Hiddensee"], 54.48, 13.05, 54.62, 13.17),
    (["Usedom"], 53.80, 13.74, 54.19, 14.30), (["Black Forest", "Schwarzwald", "Forêt-Noire"], 47.55, 7.70, 48.95, 8.60),
    (["Bavarian Forest", "Bayerischer Wald"], 48.55, 12.75, 49.25, 13.85), (["Eifel"], 49.90, 6.10, 50.75, 7.20),
    (["Allgäu", "Allgau"], 47.27, 9.90, 47.95, 10.85), (["Saxon Switzerland", "Sächsische Schweiz"], 50.85, 13.95, 51.02, 14.40),
    (["Lüneburg Heath", "Lüneburger Heide"], 52.75, 9.55, 53.35, 10.55), (["Kos"], 36.66, 26.90, 36.92, 27.37),
    (["Corfu", "Korfu", "Kerkyra", "Corfou"], 39.35, 19.60, 39.84, 20.13), (["South Tyrol", "Südtirol", "Alto Adige"], 46.21, 10.38, 47.10, 12.48),
    (["Costa Blanca"], 37.83, -0.90, 38.95, 0.24), (["Costa del Sol"], 36.27, -5.35, 36.80, -3.75), (["Algarve"], 36.95, -9.00, 37.53, -7.39),
    (["Lake Como", "Comer See", "Lago di Como"], 45.80, 9.03, 46.20, 9.42),
]
for given, south, west, north, east in BOXES:
    area(given, np.flatnonzero((lat >= south) & (lat <= north) & (lon >= west) & (lon <= east)))
used = sorted({a for s in at for a in s})
renumber = {a: n for n, a in enumerate(used)}

# ---- the files

countries = collections.defaultdict(list)
for lang in LANGS[1:2] + LANGS[:1] + LANGS[2:]:
    j = json.loads((SRC / f"country-{lang}.json").read_text())["main"][lang]["localeDisplayNames"]["territories"]
    for k, v in j.items():
        # "US-alt-short" and the like are the names people type.
        if len(k.split("-")[0]) == 2 and "variant" not in k:
            countries[k.split("-")[0]].append(v)
countries["GB"] += ["Great Britain", "Großbritannien", "Britain"]
countries["NL"] += ["Holland"]
countries["US"] += ["America", "Amerika"]
admin_ids = {v["code"]: k for k, v in admins.items()}
used_admin = sorted({places[k]["admin"] for k in ids if places[k]["admin"] in admin_ids})
used_cc = sorted(set(cc))


def pack(rows):
    c = zlib.compressobj(9, zlib.DEFLATED, -15, 9)
    return c.compress("\n".join(rows).encode()) + c.flush()


head = [
    ";".join("|".join([c, *clean(countries[c])]) for c in used_cc),
    ";".join("|".join(names(admin_ids[a])) for a in used_admin),
    ";".join("|".join(areas[a]) for a in used),
]
cc_at = {c: i for i, c in enumerate(used_cc)}
admin_at = {a: i for i, a in enumerate(used_admin)}
blocks = [pack(head)]
for start in range(0, len(ids), BLOCK):
    rows = []
    for i in range(start, min(start + BLOCK, len(ids))):
        p = places[ids[i]]
        larger = ids[owner[i]] if owner[i] >= 0 else ""
        rows.append("\t".join([
            str(ids[i]), "x" if quarter[i] else "", str(cc_at[p["cc"]]), str(admin_at.get(p["admin"], "")), str(larger),
            ",".join(str(renumber[a]) for a in sorted(at[i])), "|".join(names(ids[i])),
        ]))
    blocks.append(pack(rows))
# names.bin: block count, then for each block its first id (0 for the head) and end offset, then the blocks.
table, end = b"", 0
for n, b in enumerate(blocks):
    end += len(b)
    table += struct.pack("<II", 0 if n == 0 else ids[(n - 1) * BLOCK], end)
OUT.mkdir(parents=True, exist_ok=True)
(OUT / "names.bin").write_bytes(struct.pack("<I", len(blocks)) + table + b"".join(blocks))
# points.bin: 180 row starts (u32, one per degree of latitude from the south), then per place in
# rows west to east its longitude and latitude in 1/10000 degree (i32 each) and its id (u32).
order = sorted(range(len(ids)), key=lambda i: (min(179, int(math.floor(lat[i] + 90))), lon[i]))
rows = np.array([min(179, int(math.floor(lat[i] + 90))) for i in order])
starts = np.searchsorted(rows, np.arange(180))
body = b"".join(struct.pack("<iiI", round(lon[i] * 1e4), round(lat[i] * 1e4), ids[i]) for i in order)
(OUT / "points.bin").write_bytes(struct.pack("<180I", *starts.tolist()) + body)
print(dict(places=len(ids), areas=len(used), regions=len(used_admin), countries=len(used_cc), belong=int((owner >= 0).sum()),
           names=(OUT / "names.bin").stat().st_size, points=(OUT / "points.bin").stat().st_size))
if len(sys.argv) > 3:
    want = {int(x) for x in sys.argv[3].split(",")}
    for i, k in enumerate(ids):
        if k in want:
            print(names(k), "| city", places[ids[owner[i]]]["names"][0] if owner[i] >= 0 else None, "|", [areas[a][:3] for a in at[i]])
