"""Tries what a daemon says over its pipe, and measures it. The same for the one in Rust and the one in Blood.

    python boundary.py <crucibled.exe> <folder of its own>

Windows only, takes about ten seconds, and ends with 1 if something is wrong. The daemon is given the folder as
CRUCIBLE_DATA and is stopped at the end.
"""
import ctypes
import json
import os
import statistics
import struct
import subprocess
import sys
import time
from ctypes import wintypes

DAEMON, DATA = map(os.path.abspath, sys.argv[1:3])
ENVIRONMENT = dict(os.environ, CRUCIBLE_DATA=DATA)
MAX_PAYLOAD = 16 << 20
# What this client can do. With "long" a message may come in several frames, all but the last on the channel MORE.
CAPABILITIES = ["terminals"]
MORE = 0xFFFFFFFF
failed = False


def fingerprint(data):
    found = 0xCBF29CE484222325
    for byte in data:
        found = ((found ^ byte) * 0x100000001B3) & (2**64 - 1)
    return found


PIPE = r"\\.\pipe\crucible-%016x" % fingerprint(DATA.lower().encode())


def frame(message, channel=0):
    payload = message if isinstance(message, bytes) else json.dumps(message).encode()
    if "long" in CAPABILITIES and len(payload) > MAX_PAYLOAD and not channel:
        return struct.pack("<II", MAX_PAYLOAD, MORE) + payload[:MAX_PAYLOAD] + frame(payload[MAX_PAYLOAD:])
    return struct.pack("<II", len(payload), channel) + payload


class Client:
    def __init__(self, greets=True):
        until = time.perf_counter() + 10
        while True:
            try:
                self.pipe = open(PIPE, "r+b", buffering=0)
                break
            except OSError:
                if time.perf_counter() > until:
                    raise
                time.sleep(0.001)
        self.asked = 0
        if greets:
            self.send(hello(1))
            self.hello = self.next()

    def write(self, data):
        rest = memoryview(data)
        while rest:
            rest = rest[self.pipe.write(rest):]

    def send(self, message, channel=0):
        self.write(frame(message, channel))

    def read(self, length):
        data = bytearray()
        while len(data) < length:
            part = self.pipe.read(length - len(data))
            if not part:
                return None
            data += part
        return bytes(data)

    def next(self):
        """The next message, or None once the daemon has hung up."""
        whole = b""
        while True:
            try:
                head = self.read(8)
            except OSError:
                return None
            if not head:
                return head
            length, channel = struct.unpack("<II", head)
            if length > MAX_PAYLOAD:
                raise RuntimeError("a frame of %d bytes" % length)
            whole += self.read(length)
            if channel != MORE:
                return json.loads(whole)

    def ask(self, call):
        self.asked += 1
        self.send({"id": self.asked, "call": call})
        while (answer := self.next()) is not None and answer.get("id") != self.asked:
            pass
        return answer

    def close(self):
        self.pipe.close()


def hello(version):
    return {
        "protocol": version,
        "oldest": version,
        "program": "boundary",
        "version": "0",
        "capabilities": CAPABILITIES,
        "max_payload": MAX_PAYLOAD,
    }


def start():
    began = time.perf_counter()
    nothing = subprocess.DEVNULL
    process = subprocess.Popen([DAEMON], env=ENVIRONMENT, stdin=nothing, stdout=nothing, stderr=nothing)
    client = Client()
    return process, client, (time.perf_counter() - began) * 1000


def private_megabytes(process):
    """What it holds for itself."""

    class Memory(ctypes.Structure):
        _fields_ = [("cb", wintypes.DWORD), ("faults", wintypes.DWORD)]
        _fields_ += [(name, ctypes.c_size_t) for name in "peak set a b c d paged most private".split()]

    memory = Memory(cb=ctypes.sizeof(Memory))
    handle = wintypes.HANDLE(int(process._handle))
    ctypes.windll.psapi.GetProcessMemoryInfo(handle, ctypes.byref(memory), memory.cb)
    return memory.private / 2**20


def check(what, holds):
    global failed
    failed |= not holds
    print("ok  " if holds else "FAIL", what)


def works(client):
    answer = client.ask("status")
    return bool(answer) and answer["ok"]["reply"] == "status"


def measure(process, client):
    print("private memory at rest: %.1f MB" % private_megabytes(process))
    trips = []
    for _ in range(3000):
        began = time.perf_counter()
        client.ask("status")
        trips.append((time.perf_counter() - began) * 1e6)
    trips.sort()
    print("one question and its answer: median %.0f us, p99 %.0f us" % (trips[1500], trips[2970]))
    rounds, at_once = 100, 200
    questions = b"".join(frame({"id": 10**6 + i, "call": "status"}) for i in range(at_once))
    began = time.perf_counter()
    for _ in range(rounds):
        client.write(questions)
        for _ in range(at_once):
            client.next()
    print("200 questions at once: %.0f answers/s" % (rounds * at_once / (time.perf_counter() - began)))


def try_everything(process, client):
    snapshot = client.ask("subscribe")["ok"]
    # Two daemons with nothing in their folders have to print the same here.
    print("what a new installation shows: %016x" % fingerprint(json.dumps(snapshot, sort_keys=True).encode()))

    other = Client(greets=False)
    other.write(struct.pack("<II", 1 << 30, 0))
    check("a first frame that is too large ends the connection", other.next() is None)
    other = Client(greets=False)
    other.send(b"no json")
    check("so does one that is not JSON", other.next() is None)
    other = Client(greets=False)
    other.send(hello(9))
    told = other.next()
    check("a client that is too new is told the version, then let go", told and told["protocol"] == 1)
    check("and nothing more comes", other.next() is None)

    other = Client()
    other.send({"id": 5, "call": "no_such_thing"})
    check("an unknown call is refused", other.next()["err"]["kind"] == "invalid")
    check("and the connection goes on", works(other))
    other.send({"a": 1}, channel=77)
    check("a frame for a channel nobody opened is passed over", works(other))
    for byte in frame({"id": 9, "call": "status"}):
        other.write(bytes([byte]))
    check("a frame may come byte by byte", other.next()["id"] == 9)

    for _ in range(200):
        Client(greets=False).close()
    for _ in range(100):
        other = Client()
        other.send({"id": 1, "call": "subscribe"})
        other.close()
    check("300 that leave at once do no harm", works(client))
    many = [Client() for _ in range(150)]
    check("150 at the same time are served", all(works(it) for it in many))
    print("private memory with them: %.1f MB" % private_megabytes(process))
    for it in many:
        it.close()

    slow = Client()
    for i in range(400):
        slow.send({"id": i, "call": "subscribe"})
    check("one that does not read keeps nobody waiting", works(client))
    before = written()
    second = subprocess.run([DAEMON], env=ENVIRONMENT, stdin=subprocess.DEVNULL, capture_output=True, timeout=20)
    check("a second daemon for the same folder ends by itself", second.returncode != 0)
    check("and writes nothing into the log of the first", written() == before)
    check("it says that it stops", client.ask("shutdown")["ok"]["reply"] == "shutting_down")
    try:
        check("and does, although one does not read", process.wait(20) == 0)
    except subprocess.TimeoutExpired:
        check("and does, although one does not read", False)
    slow.close()


def written():
    """The log without what clients leave in it."""
    with open(os.path.join(DATA, "crucibled.log"), encoding="utf-8") as log:
        return [line for line in log if "connected" not in line]


def main():
    os.makedirs(DATA, exist_ok=True)
    times = []
    for _ in range(5):
        process, client, took = start()
        times.append(took)
        client.ask("shutdown")
        client.close()
        process.wait(20)
    print("from its start until it greets: median %.0f ms" % statistics.median(times))
    process, client, _ = start()
    try:
        time.sleep(3)
        measure(process, client)
        try_everything(process, client)
    finally:
        if process.poll() is None:
            process.kill()
    return int(failed)


if __name__ == "__main__":
    sys.exit(main())
