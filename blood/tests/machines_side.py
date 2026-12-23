"""Plays `ssh` and `virsh` for machines.py. Nothing here reaches another computer. Each call is noted in the folder that
STAND_IN_NOTED names, with what it was given to read. The file `plays` there changes what is played."""
import json
import os
import sys
import time

NOTED = os.environ["STAND_IN_NOTED"]
HOST = """host|atlas
os|Debian GNU/Linux 13 (trixie)
up|%s
virsh|ok
vm|win11|%s
vm|builder|shut off
vm|other|paused
vm|plain|running
addr|win11|192.168.122.5
addr|plain|192.168.122.7
addr|other|-oProxyCommand=x
vmvnc|win11|vnc://127.0.0.1:0
vnc|5900
vnc|5901
mem|34359738368|17179869184
disk|1000|250
nvidia|NVIDIA GeForce RTX 4090, 12, 1024, 24576, 41
amd|7|100|200
domtime|0|1000000000
dom|0|Domain: 'win11'
dom|0|cpu.time=1000000000
dom|0|vcpu.current=4
dom|0|balloon.current=8388608
cpu|16|12.5
domtime|1|2000000000
dom|1|Domain: 'win11'
dom|1|cpu.time=2333333333
dom|1|vcpu.current=4
dom|1|balloon.current=8388608
dom|1|balloon.usable=4194304
dom|1|Domain: 'plain'
dom|1|balloon.current=1024
dom|1|balloon.unused=-5
"""
WINDOWS = "mem|17179869184|8589934592\r\ndisk|500|100\r\ncpu|4|33\r\nvnc|5902\r\n"
LINUX = "vnc|5905\nmem|100|50\ncpu|2|1.25\n"
out = sys.stdout.buffer
noted = 0


def plays():
    try:
        return json.load(open(os.path.join(NOTED, "plays"), encoding="utf-8"))
    except OSError:
        return {}


def note(it):
    global noted
    noted += 1
    name = "%020d-%d-%06d.json" % (time.time_ns(), os.getpid(), noted)
    with open(os.path.join(NOTED, name + "~"), "w", encoding="utf-8") as file:
        json.dump(it, file)
    os.replace(os.path.join(NOTED, name + "~"), os.path.join(NOTED, name))


def say(text, code=0, errors=""):
    out.write(text if isinstance(text, bytes) else text.encode())
    out.flush()
    sys.stderr.buffer.write(errors.encode())
    sys.stderr.flush()
    os._exit(code)


def virsh(arguments):
    note({"virsh": arguments})
    play = plays().get("virsh")
    asked = arguments[2:]
    if play and (play[0] in asked or play[0] == "all"):
        say("", 1, play[1])
    if asked[0] == "list":
        say(" Id   Name      State\n--------------------------\n 1    builder   running\n -    win11     shut off\n 3    db        paused\n 4    odd       in shutdown\n\n")
    if asked[0] == "dominfo":
        say("Id:             1\nName:           x\nCPU(s):         4\nMax memory:     8388608 KiB\nUsed memory:    1 KiB\n" if asked[1] != "db" else "Name: db\n")
    if asked[0] == "snapshot-list":
        if asked[1] == "win11":
            say("", 1, "error: no snapshots here\n")
        say(" Name     Creation Time               State\n-----------------------------\n updated  2024-03-01 10:00:00 +0100   running\n clean    2024-01-01 10:00:00 +0100   shutoff\n")
    if asked[0] == "domifaddr":
        say(" Name       MAC address          Protocol     Address\n-----------------\n vnet0      52:54:00:aa:bb:cc    ipv6         fe80::1/64\n vnet0      52:54:00:aa:bb:cc    ipv4         192.168.122.5/24\n vnet0 x ipv4 bad/24\n")
    if asked[0] == "vncdisplay":
        shown = {"win11": "\n", "odd": "far:1\n", "off": None}.get(asked[1], ":%d\n\n" % (plays().get("port", 5900) - 5900))
        say(shown or "", 0 if shown else 1, "" if shown else "error: Domain is not running\n\n")
    say("done\n")


def wanted(stream, count):
    data = b""
    while len(data) < count:
        part = stream.read(count - len(data))
        if not part:
            os._exit(0)
        data += part
    return data


class Server:
    """A VNC server that speaks as RFB says, and draws a picture that moves with every key and click."""
    SIZE = (1700, 40)

    def __init__(self, stdin, send):
        self.read, self.send, self.drawn = (lambda count: wanted(stdin, count)), send, 0

    def serve(self):
        self.read(1)
        width, height = self.SIZE
        self.send(width.to_bytes(2, "big") + height.to_bytes(2, "big") + bytes([32, 24, 0, 1, 0, 255, 0, 255, 0, 255, 16, 8, 0, 0, 0, 0]) + b"\0\0\0\4desk")
        while True:
            kind = self.read(1)[0]
            if kind == 0:
                note({"format": self.read(19).hex()})
            elif kind == 2:
                count = int.from_bytes(self.read(3)[1:], "big")
                note({"encodings": self.read(4 * count).hex()})
            elif kind == 3:
                asked = self.read(9)
                if not asked[0] or not self.drawn:
                    self.draw()
                elif self.drawn == 1:
                    self.draw()
            elif kind == 4:
                note({"key": self.read(7).hex()})
                self.drawn = 1
            elif kind == 5:
                note({"pointer": self.read(5).hex()})
                self.drawn = 1
            elif kind == 6:
                note({"cut": self.read(int.from_bytes(self.read(7)[3:], "big")).hex()})

    def draw(self):
        self.drawn += 1
        width, height = self.SIZE
        row = b"".join(bytes([x & 255, x >> 4 & 255, 40 * (self.drawn % 6), 0]) for x in range(width))
        self.send(b"\0\0\0\1" + bytes(4) + width.to_bytes(2, "big") + height.to_bytes(2, "big") + bytes(4) + row * height)


def screen(port):
    """What a connection to that port of the machine finds."""
    stdin = sys.stdin.buffer.raw

    def send(data):
        out.write(data)
        out.flush()

    if port == 5903:
        os._exit(0)
    if port == 5904:
        time.sleep(25)
        os._exit(0)
    if port == 5909:
        send(b"SSH-2.0-OpenSSH_9.9\r\n")
        wanted(stdin, 1)
    old = port == 5907
    send(b"RFB 003.003\n" if old else b"RFB 003.889\n")
    note({"version": wanted(stdin, 12).decode()})
    if port == 5902:
        send(b"\0" + (12).to_bytes(4, "big") + b" It is busy.")
        wanted(stdin, 1)
    # The password is asked for by the first one, by a virtual machine and by the oldest.
    kind = 2 if port in (5900, 5906, 5907, 5911) else 1
    if old:
        send(kind.to_bytes(4, "big"))
    else:
        send(bytes([2, 19, kind]))
        note({"kind": wanted(stdin, 1)[0]})
    if kind == 2:
        send(bytes(range(16)))
        note({"answer": wanted(stdin, 16).hex()})
    if port == 5906:
        send((1).to_bytes(4, "big") + (5).to_bytes(4, "big") + b"wrong")
        wanted(stdin, 1)
    send(bytes(4))
    if port >= 5910:
        Server(stdin, send).serve()
    send(b"first words")
    while True:
        data = os.read(0, 65536)
        if not data:
            os._exit(0)
        for at in range(len(data)):
            it = data[at:at + 1]
            if it == b"B":
                for i in range(64):
                    send(bytes([i]) * 131072)
            elif it == b"E":
                os._exit(0)
            else:
                send(it.upper())


def ssh(arguments):
    at = arguments.index("--")
    options, target, command = arguments[:at], arguments[at + 1], arguments[at + 2:]
    if "-W" in options:
        note({"ssh": arguments})
        screen(int(options[options.index("-W") + 1].rsplit(":", 1)[1]))
    read = sys.stdin.buffer.read()
    line = command[0] if command else ""
    note({"ssh": arguments, "read": read.decode()})
    state = plays().get(target)
    if state:
        if state[0]:
            time.sleep(state[0])
        say(state[1], state[2], state[3])
    if "crucible-going" in read.decode():
        say("crucible-going\n", 255, "Connection to atlas closed by remote host.\n")
    if read.startswith(b"export LC_ALL=C\necho"):
        say(HOST % (plays().get("up", 86400), plays().get("win11", "running")))
    if target.startswith("me@"):
        say(LINUX)
    if line.startswith("powershell"):
        say(WINDOWS)
    if "domdisplay" in line:
        say("vnc://0.0.0.0:%d\n" % (plays().get("display", 1)) if "nowhere" not in line else "\n")
    if "stuck" in line:
        say("", 1, "error: Failed to start domain 'stuck'\nerror: it is stuck\n")
    say("")


if __name__ == "__main__":
    if sys.argv[1] == "-c":
        virsh(sys.argv[1:])
    ssh(sys.argv[1:])
