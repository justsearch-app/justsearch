#!/usr/bin/python3 -B
"""A local vector peer for the MCP process tests. It observes controls without writing them."""
import json
import os
from pathlib import Path
import queue
import signal
import struct
import sys
import threading
import time

config = json.loads(sys.argv[2])
root = Path(config["library"]).parent
requests = queue.Queue()
stalled = threading.Event()


def watch():
    source = sys.stdin.buffer
    while header := source.read(16):
        magic, number, count = struct.unpack("<4sQI", header)
        assert magic == b"EMRQ"
        for _ in range(count):
            (size,) = struct.unpack("<I", source.read(4))
            assert len(source.read(size)) == size
        requests.put((number, count))
    os._exit(0)


def frame(data):
    sys.stdout.buffer.write(struct.pack("<Q", len(data)) + data)
    sys.stdout.buffer.flush()


def field(text):
    data = text.encode()
    return struct.pack("<I", len(data)) + data


signal.alarm(40)
threading.Thread(target=watch, daemon=True).start()
while (root / "delay").exists():
    time.sleep(0.01)
runtime = bytes.fromhex("fc44112fbe06d7d689c57e11d3862031f64711007e4ee020f8eed5185fd2c1d3")
frame(b"\x00" + field(config["maker"]) + field("fixture") + runtime * 2 + struct.pack("<I", config["threads"]))
while True:
    number, count = requests.get()
    if count and (root / "refuse").exists():
        os._exit(7)
    if count and (root / "stall").exists():
        # A third thread makes the stalled exchange observable in /proc without a log.
        threading.Thread(target=stalled.wait, daemon=True).start()
        stalled.wait()
    row = struct.pack("<IIf", 2, 384, 1.0) + bytes(383 * 4)
    frame(struct.pack("<BQI", 2, number, count) + row * count)
