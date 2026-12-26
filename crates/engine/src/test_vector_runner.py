"""A framed peer for the search startup and silence tests."""
import json
from pathlib import Path
import struct
import sys
import time

config = json.loads(sys.argv[2])
root = Path(config["library"]).parent
starts = root / "starts"
first = not starts.exists()
with starts.open("a") as log:
    log.write("start\n")
if CASE == "waiting":
    while not (root / "ready").exists():
        time.sleep(0.005)

incoming = sys.stdin.buffer
outgoing = sys.stdout.buffer


def field(text):
    raw = text.encode("utf-8")
    return struct.pack("<I", len(raw)) + raw


def send(payload):
    outgoing.write(struct.pack("<Q", len(payload)) + payload)
    outgoing.flush()


send(b"\x00" + field(config["maker"]) + field("fixture") + bytes([42]) * 64
     + struct.pack("<I", config["threads"]))
while header := incoming.read(16):
    magic, request, count = struct.unpack("<4sQI", header)
    if magic != b"EMRQ":
        break
    for _ in range(count):
        size, = struct.unpack("<I", incoming.read(4))
        incoming.read(size)
    if CASE == "silent" and first:
        time.sleep(10)
    vector = struct.pack("<IIf", 2, 384, 1.0) + bytes(383 * 4)
    send(struct.pack("<BQI", 2, request, count) + vector * count)
