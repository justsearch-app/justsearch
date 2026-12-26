"""Test reader for the engine's text pipe, with a fault on request two."""
import os
import struct
import sys
import time

log_path, fault, role, *bounds = sys.argv[1:]
limit = dict(arg.split("=") for arg in bounds)
source, sink = sys.stdin.buffer, sys.stdout.buffer
pid = os.getpid()


def log(msg):
    with open(log_path, "a", encoding="utf-8") as log_file:
        log_file.write(f"{msg}\n")


def number(n):
    return struct.pack("<Q", n)


def part(name, content):
    return bytes([len(name)]) + name + number(len(content)) + content


def answer(text):
    return part(b"outcome", b"full") + part(b"text", text)


def reply(token, body, status=0):
    return token + bytes([status]) + number(len(body)) + body


log(f"start {pid} {role}")
if role != "stream":
    data = source.read()
    log(f"fresh {data.hex()}")
    sink.write(answer(data))
    sys.exit(0)

n = 0
while True:
    if n == 1 and fault == "unsolicited" and not os.path.exists(log_path + ".fault-fired"):
        # Wait until the caller has accepted session one's first answer. A replacement
        # session gives clean answers so its first request tests recovery.
        while not os.path.exists(log_path + ".release"):
            time.sleep(0.001)
        with open(log_path + ".fault-fired", "x"):
            pass
        log(f"fault {pid} {fault}")
        sink.write(reply(number(0), answer(b"unsolicited")))
        sink.flush()
    size = source.read(8)
    if not size:
        break
    n += 1
    length = struct.unpack("<Q", size)[0]
    log(f"request {pid} {n}")
    injected = fault if n == 2 else ""
    if injected and injected != "unsolicited":
        log(f"fault {pid} {injected}")
    if injected == "early":
        sink.write(reply(number(0), answer(b"early response")))
        sink.flush()
    if injected == "crash":
        sys.exit(70)
    if injected in ("hang", "slow"):
        time.sleep(600 if injected == "hang" else int(limit["ms"]) / 1000)
        sys.exit(124)
    data = source.read(length)
    token = source.read(8)
    body = answer(data)
    if injected == "junk":
        sink.write(b"wrong wire")
        break
    if injected == "partial":
        sink.write(reply(token, body)[:-5])
        break
    if injected == "oversized":
        sink.write(token + b"\0" + number(2**63))
        break
    if injected == "closed":
        os.close(1)
        time.sleep(600)
    if injected == "memory":
        body = part(b"outcome", b"over memory-bytes")
    if injected == "recognize":
        body += part(b"to-recognize", b"1\n")
    if injected == "malformed":
        body = answer(b"\xff")
    wire = reply(token, body, 74 if injected == "unread" else 0)
    sink.write(wire)
    if injected == "extra":
        sink.write(wire)
    sink.flush()
    sink.write(source.read(8))
    sink.flush()
