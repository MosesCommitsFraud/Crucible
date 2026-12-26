"""Plays `ssh` and `virsh` for machines.py. Nothing here reaches another computer. Each call is noted in the folder that
STAND_IN_NOTED names, with what it was given to read. The file `plays` there changes what is played."""
import base64
import hashlib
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
FILES = {"notes.txt": b"\xef\xbb\xbfone\r\ntwo\r\nthree\r\n", "plain.txt": "ä\nb\nb\n".encode(), "odd.bin": b"\xff\xfe", "large.bin": b"x" * (2 * 1024 * 1024 + 5), "long.txt": b"y" * 90000 + b"\n" + b"z" * 90000 + b"\n"}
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
        say(" Id   Name      State\n--------------------------\n 1    builder   running\n -    win11     shut off\n 3    db        paused\n 4    odd       in shutdown\n -    my old pc   shut off\n\n")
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
    """A VNC server that speaks as RFB says, and draws a picture that changes with every key and click."""

    def __init__(self, stdin, send, size):
        self.read, self.send, self.size, self.events, self.asked, self.changed = (lambda count: wanted(stdin, count)), send, size, 0, False, True

    def serve(self):
        self.read(1)
        width, height = self.size
        self.send(width.to_bytes(2, "big") + height.to_bytes(2, "big") + bytes([32, 24, 0, 1, 0, 255, 0, 255, 0, 255, 16, 8, 0, 0, 0, 0]) + b"\0\0\0\4desk")
        while True:
            kind = self.read(1)[0]
            if kind == 0:
                note({"format": self.read(19).hex()})
            elif kind == 2:
                count = int.from_bytes(self.read(3)[1:], "big")
                note({"encodings": self.read(4 * count).hex()})
            elif kind == 3:
                self.changed = not self.read(9)[0] or self.changed
                self.asked = True
            elif kind == 4:
                key = self.read(7)
                note({"key": key.hex()})
                # F5 makes the screen smaller.
                if key[-2:] == b"\xff\xc2" and key[0]:
                    self.size = (640, 30)
                    self.send(b"\0\0\0\1" + bytes(4) + (640).to_bytes(2, "big") + (30).to_bytes(2, "big") + b"\xff\xff\xff\x21")
                self.happens()
            elif kind == 5:
                note({"pointer": self.read(5).hex()})
                self.happens()
            elif kind == 6:
                note({"cut": self.read(int.from_bytes(self.read(7)[3:], "big")).hex()})
            if self.asked and self.changed:
                self.draw()

    def happens(self):
        self.events += 1
        self.changed = True

    def draw(self):
        self.asked, self.changed = False, False
        width, height = self.size
        row = b"".join(bytes([x & 255, x >> 4 & 255, 40 * (self.events % 6), 0]) for x in range(width))
        half = height // 2 * width * 4
        # The lower half is a copy of the upper one.
        self.send(b"\2\0\0\0\2" + bytes(4) + width.to_bytes(2, "big") + (height // 2).to_bytes(2, "big") + bytes(4) + (row * height)[:half]
                  + bytes(2) + (height // 2).to_bytes(2, "big") + width.to_bytes(2, "big") + (height // 2).to_bytes(2, "big") + b"\0\0\0\1" + bytes(4))


def screen(port):
    """What a connection to that port of the machine finds."""
    stdin = sys.stdin.buffer.raw

    def send(data):
        out.write(data)
        out.flush()

    if port == 5903:
        os._exit(0)
    if port == 3389:
        # The client speaks first here.
        while data := os.read(0, 65536):
            if data == b"end":
                os._exit(0)
            send(data.upper())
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
        Server(stdin, send, (1700, 40) if port < 5912 else (64, 16)).serve()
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


def next_of(all, name):
    """The next of several answers, and the last one again and again."""
    counted = os.path.join(NOTED, "count-" + name)
    at = int(open(counted).read()) if os.path.exists(counted) else 0
    with open(counted, "w") as file:
        file.write(str(at + 1))
    return all[min(at, len(all) - 1)] if all else ""


def scp(arguments):
    """Notes what is sent, and of a script also what is in it."""
    files = arguments[arguments.index("--") + 1:-1]
    note({"scp": arguments, "scripts": [hashlib.sha256(open(it, "rb").read()).hexdigest() for it in files if it.endswith(".ps1")], "there": [os.path.exists(it) for it in files]})
    say("", *plays().get("scp", [0, ""]))


def work(line, read):
    """What agents do there. The files have the same names on both systems."""
    if "renew.ps1 " in line:
        part = line.split("renew.ps1 ")[1]
        note({"part": line})
        say(next_of(plays().get("parts", {}).get(part, []), part.replace(" ", "")))
    windows = line.startswith("powershell")
    script = base64.b64decode(line.rsplit(" ", 1)[1]).decode("utf-16-le") if windows else line
    note({"script": script})
    if "LastBootUpTime" in script:
        say("up|%s\r\n" % next_of(plays().get("up", []), "up"))
    if "Rename-Computer" in script:
        say("crucible-going\r\n")
    if "COMPUTERNAME" in script:
        say("name|%s|\r\n" % plays().get("named", "ROB"))
    if script.endswith("'looked'"):
        say(plays().get("work", "looked\r\n"))
    name = next((it for it in FILES if it in script), None)
    if "ReadAllBytes" in script or script.startswith("cat -- "):
        if name is None:
            say("", 1, "cat: no such file\r\n" + "x" * 600)
        text = FILES[name]
        say(base64.encodebytes(text).replace(b"\n", b"\r\n") if windows else text)
    if "CreateDirectory" in script or "mkdir -p" in script:
        say("", 0 if name else 1, "" if name else "it is full")
    script = read if windows else line
    at = script.find("play {")
    if at >= 0:
        play = json.loads(script[at + 5:])
        time.sleep(play.get("sleeps", 0))
        say(play.get("out", "") * play.get("times", 1), play.get("code", 0) if not windows or not play.get("code") else 1,
            play.get("errors", "") + ("crucible-exit:%d\r\n" % play.get("code", 0) if windows else ""))


def ssh(arguments):
    at = arguments.index("--")
    options, target, command = arguments[:at], arguments[at + 1], arguments[at + 2:]
    if "-W" in options:
        note({"ssh": arguments})
        screen(int(options[options.index("-W") + 1].rsplit(":", 1)[1]))
    read = sys.stdin.buffer.read()
    line = command[0] if command else ""
    made = read.endswith(b"-aA1\n")
    note({"ssh": arguments, "read": "a new word, %s" % (len(read) > 40 and read.count(b"\n") == 1) if made else read.decode()})
    state = plays().get(target)
    if state:
        if state[0]:
            time.sleep(state[0])
        say(state[1], state[2], state[3])
    if made:
        say(*plays().get("lets_in", ["port|3389\r\nuser|bob\r\nword|the one that counts\r\n"]))
    if b"hypr-rdp" in read:
        say(*plays().get("desktop", [""]))
    if "crucible-copies.lock" in read.decode():
        say("", *plays().get(read.decode().split()[-1], [0, ""]))
    if "crucible-going" in read.decode():
        say("crucible-going\n", 255, "Connection to atlas closed by remote host.\n")
    if read.startswith(b"export LC_ALL=C\necho"):
        say(HOST % (plays().get("up", 86400), plays().get("win11", "running")) + plays().get("host", ""))
    if "screenshot" in line:
        say(*{"plain": (b"P6\n# from QEMU\n4 2\n255\n" + bytes(range(24)),), "builder": (b"P6 4 2 255 cut",)}.get(next((it for it in ("plain", "builder", "gone") if it in line), ""), ("", 1, "error: Domain is off\n")))
    if "awk" in line and "ipv4" in line:
        say({"plain": "192.168.122.7\n", "rob": "192.168.122.9\n", "renewal": "192.168.122.11\n"}.get(next((it for it in ("plain", "stuck", "rob", "renewal") if it in line), ""), "192.168.122.5\n" if "win11" in line else ""))
    work(line, read.decode())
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
    if sys.argv[1:3] == ["-p", "-q"]:
        scp(sys.argv[1:])
    ssh(sys.argv[1:])
