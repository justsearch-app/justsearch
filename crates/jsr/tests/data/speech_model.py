#!/usr/bin/python3 -B
"""A stand-in for `jsr-embed listen`: the first sample of a minute says which line of `said` beside
it is heard, a word every half second. `asked` gets that number, a line for each minute."""
import json
import signal
import struct
import sys
from pathlib import Path

config = json.loads(sys.argv[2])
assert sys.argv[1] == "listen"
root = Path(config["library"]).parent
said = (root / "said").read_text().splitlines()
MAKER = "granite-speech-5-int8;model={};tokenizer={};listen=1".format(
    config["model"]["sha256"], config["tokenizer"]["sha256"]
)
RUNTIME = bytes.fromhex("fc44112fbe06d7d689c57e11d3862031f64711007e4ee020f8eed5185fd2c1d3")


def frame(data):
    sys.stdout.buffer.write(struct.pack("<Q", len(data)) + data)
    sys.stdout.buffer.flush()


def field(text):
    return struct.pack("<I", len(text.encode())) + text.encode()


signal.alarm(40)
frame(b"\0" + field(MAKER) + field("stand-in") + RUNTIME * 2 + struct.pack("<I", config["threads"]))
while header := sys.stdin.buffer.read(16):
    magic, number, count = struct.unpack("<4sQI", header)
    assert magic == b"EMRQ"
    out = struct.pack("<BQI", 2, number, count)
    for _ in range(count):
        (size,) = struct.unpack("<I", sys.stdin.buffer.read(4))
        which = struct.unpack_from("<h", sys.stdin.buffer.read(size))[0] - 1000
        with open(root / "asked", "a") as log:
            log.write(f"{which}\n")
        words = said[which].split()
        out += struct.pack("<I", len(words))
        for at, word in enumerate(words):
            out += struct.pack("<II", at * 500, at * 500 + 400) + field(word)
    frame(out)
