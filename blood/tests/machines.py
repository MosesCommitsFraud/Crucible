"""Lets both daemons look after the same machines and virtual machines, and compares what they say, what they asked `ssh` and
`virsh`, and which bytes of a screen arrive.

    python machines.py <crucibled.exe in Rust> <crucibled.exe in Blood> <folder with stand_in.rs built as ssh.exe> <folder of its own>

Windows only, takes about a minute, and ends with 1 if something differs. Both programs are stand-ins, and are the only
ones to be found. The folder must be empty or not there.
"""
import ctypes
import hashlib
import json
import msvcrt
import os
import re
import shutil
import socket
import struct
import sys
import threading
import time
from ctypes import wintypes

HERE = os.path.dirname(os.path.abspath(__file__))
base = {"__name__": "agent", "__file__": os.path.join(HERE, "agent.py")}
exec(compile(open(base["__file__"], encoding="utf-8").read(), "agent.py", "exec"), base)
base["TIMES"].update(("at", "made"))
ATLAS = {"id": "atlas", "name": "Atlas", "ssh": {"target": "anna@atlas", "port": 2222, "key": "C:/a key", "jump": "gate"}}


class Daemon(base["Daemon"]):
    def __init__(self, name, program):
        self.programs = os.path.join(base["ROOT"], name + "-programs")
        self.noted = os.path.join(base["ROOT"], name + "-noted")
        os.makedirs(self.programs)
        os.makedirs(self.noted)
        for it in ("ssh.exe", "virsh.exe"):
            shutil.copy(os.path.join(base["STAND_IN"], "ssh.exe"), os.path.join(self.programs, it))
        # The one in Rust looks beside itself first, and nothing else is on the path.
        super().__init__(name, shutil.copy(program, os.path.join(self.programs, "crucibled.exe")))
        environment = self.space["ENVIRONMENT"]
        side = os.path.join(HERE, "machines_side.py")
        environment.update(STAND_IN_SSH=side, STAND_IN_VIRSH=side, STAND_IN_NOTED=self.noted, PATH=self.programs)
        environment.pop("LIBVIRT_DEFAULT_URI", None)
        for it in ("ssh.exe", "virsh.exe"):
            assert not os.path.exists(os.path.join(os.environ["SYSTEMROOT"], "System32", it)) and not os.path.exists(os.path.join(os.environ["SYSTEMROOT"], it))
        self.answers, self.shown, self.number, self.ear = {}, {}, 0, 0

    def begin(self):
        self.process, self.client, _ = self.space["start"]()

    def wait(self, what, why, seconds=30):
        """Reads until that is so. Nothing is written while a read waits, as Windows does one after the other."""
        end, there, pipe = time.perf_counter() + seconds, wintypes.DWORD(), msvcrt.get_osfhandle(self.client.pipe.fileno())
        while not what():
            if not ctypes.windll.kernel32.PeekNamedPipe(wintypes.HANDLE(pipe), None, 0, None, ctypes.byref(there), None):
                raise RuntimeError("%s hung up before %s" % (self.name, why))
            if there.value == 0:
                if time.perf_counter() > end:
                    raise RuntimeError("%s: waited in vain until %s" % (self.name, why))
                time.sleep(0.001)
                continue
            length, channel = struct.unpack("<II", self.client.read(8))
            data = self.client.read(length) if length else b""
            if channel:
                self.shown.setdefault(channel, []).append(data)
            else:
                it = json.loads(data)
                if "id" in it:
                    self.answers[it["id"]] = {key: it[key] for key in ("ok", "err") if key in it}

    def send(self, call, **more):
        self.number += 1
        self.client.send({"id": self.number, "call": call, **more})
        return self.number

    def quiet(self, call, **more):
        id = self.send(call, **more)
        self.wait(lambda: id in self.answers, "%s %s is answered" % (call, more), 40)
        return self.answers[id]

    def ask(self, call, what="", **more):
        answer = self.quiet(call, **more)
        self.said.append(("%s %s %s" % (call, what, json.dumps(more)), answer))
        return answer

    def plays(self, **what):
        with open(os.path.join(self.noted, "plays~"), "w", encoding="utf-8") as file:
            json.dump(what, file)
        os.replace(os.path.join(self.noted, "plays~"), os.path.join(self.noted, "plays"))

    def notes(self, what, sort=False, looks=True):
        """What the stand-ins were asked since the last time. When a look is due differs from run to run."""
        time.sleep(0.1)
        found = []
        for it in sorted(os.listdir(self.noted)):
            if it.endswith(".json"):
                found.append(json.load(open(os.path.join(self.noted, it), encoding="utf-8")))
                os.remove(os.path.join(self.noted, it))
        self.said.append((what, [it for it in (sorted(found, key=json.dumps) if sort else found) if looks or not is_look(it)]))

    def looked(self, what):
        """What is known once every machine was looked at."""
        end = time.perf_counter() + 30
        while True:
            answer = self.quiet("machines", watched=False)
            if all("seen" in it for it in answer["ok"]["machines"]):
                break
            assert time.perf_counter() < end, "all were looked at"
            time.sleep(0.05)
        self.said.append((what, answer))
        return answer["ok"]["machines"]

    def given_back(self, what):
        """What is asked once a look finds that a virtual machine has less than it should. That goes on by itself."""
        end = time.perf_counter() + 30
        while True:
            self.quiet("machines", watched=True)
            found = [json.load(open(os.path.join(self.noted, it), encoding="utf-8")) for it in os.listdir(self.noted) if it.endswith(".json")]
            found = [it for it in found if it.get("read", "").endswith("\nbalance\n")]
            if found:
                break
            assert time.perf_counter() < end, "memory was given back"
            time.sleep(0.05)
        time.sleep(0.2)
        self.said.append((what, found[0]))
        for it in os.listdir(self.noted):
            if it.endswith(".json"):
                os.remove(os.path.join(self.noted, it))

    def end(self):
        self.send("shutdown")
        try:
            self.wait(lambda: False, "it ended", 20)
        except (OSError, RuntimeError):
            pass
        self.process.wait(15)

    def even(self, it, key=""):
        if isinstance(it, str) and it.startswith("malformed control message"):
            return "it was malformed"
        if isinstance(it, str):
            it = re.sub(r"(HostKeyAlias=crucible-\w+-\w+-)\d+", r"\1then", it)
        return "a port" if key == "port" and it == self.ear else super().even(it, key)


base["Daemon"] = Daemon


def story(d):
    d.begin()
    described(d)
    tried(d)
    acts(d)
    copies(d)
    here(d)
    screens(d)
    desktops(d)
    forgotten(d)
    kept = json.load(open(os.path.join(d.data, "machines.json"), encoding="utf-8"))
    d.said.append(("what is kept", kept))
    d.end()
    for it in ("virsh.exe", "ssh.exe"):
        for _ in range(300):
            try:
                os.remove(os.path.join(d.programs, it))
                break
            except PermissionError:
                # One that was ended is not gone at once.
                time.sleep(0.1)
    d.begin()
    d.looked("without ssh")
    for call, more in (("vms", {}), ("vm_act", {"vm": "builder", "act": "start"}), ("watch_screen", {"vm": "builder", "channel": 7}), ("machine_act", {"machine": "atlas", "act": "restart"}),
                       ("watch_machine_screen", {"machine": "atlas", "vm": None, "channel": 8})):
        d.ask(call, "without programs", **more)
    d.end()


VMS = [
    {"id": "win", "name": "Windows 11", "domain": "win11", "guest": {"windows": True, "user": "anna"}, "screen": {"password": {"is": "for win"}}},
    {"id": "build", "name": "Builder", "domain": "builder", "guest": {"address": "10.0.0.7", "user": "me", "port": 23, "key": "/k"}, "screen": {"inside": True, "port": 5901, "password": "none"}},
    {"id": "plain", "name": "Plain", "domain": "plain", "guest": {"user": "me"}},
    {"id": "gone", "name": "Gone", "domain": "gone"},
    {"id": "stuck", "name": "Stuck", "domain": "stuck"},
]
FULL = {**ATLAS, "wake": {"mac": "00:00:5e:00:53:01", "broadcast": "127.0.0.1", "port": 9}, "libvirt": "qemu+unix:///system", "screen": {"password": {"is": "a secret"}},
        "vms": VMS, "agents": {"see": True}}


def described(d):
    d.ask("machines", watched=True)
    d.plays(**{"far": [0, "", 255, "ssh: connect to host far port 22: Connection timed out\r\n"], "locked": [0, "", 255, "Warning: Permanently added 'locked'.\r\nanna@locked: Permission denied (publickey).\r\nbye\r\n"], "odd": [0, "hm", 3, ""]})
    d.quiet("save_machine", machine=FULL)
    d.looked("after a look")
    d.notes("a look", sort=True)
    for name in ("far", "locked", "odd"):
        d.quiet("save_machine", machine={"id": name, "name": name, "ssh": {"target": name}, "vms": [{"id": "a", "name": "a", "domain": "a"}]})
    d.looked("four machines")
    d.notes("three looks", sort=True)
    # What a window got may come back, and a password only counts for where it was.
    veiled = d.quiet("machines", watched=False)["ok"]["machines"][0]["machine"]
    changed = {**veiled, "name": "Atlas 2", "vms": veiled["vms"] + [{"id": "new", "name": "n", "domain": "n", "screen": {"password": "kept"}}]}
    d.quiet("save_machine", machine=changed)
    d.looked("with a new name")
    d.notes("known ports are not asked for once it is new", sort=True)
    d.said.append(("the file", json.load(open(os.path.join(d.data, "machines.json"), encoding="utf-8"))))
    for more in ({"id": ""}, {"id": "a b"}, {"name": " "}, {"ssh": {"target": "-oProxyCommand=x"}}, {"ssh": {"target": "a", "port": 0}}, {"ssh": {"target": "a", "key": "a\"b"}}, {"ssh": {"target": "a", "jump": "a b"}},
                 {"wake": {"mac": "00:11"}}, {"wake": {"mac": "001122334455", "broadcast": "all"}}, {"libvirt": "a b"}, {"libvirt": "'"}, {"screen": {"port": 0}}, {"screen": {"host": "a b"}},
                 {"vms": [{"id": "a", "name": "a", "domain": "-a"}]}, {"vms": [{"id": "a", "name": "a", "domain": "a"}] * 2}, {"vms": [{"id": "a", "name": "a", "domain": "a", "guest": {"user": "a b"}}]},
                 {"rdp": {"user": "a"}}, {"rdp": {"password": {"is": "x"}}, "ssh": {"target": "far"}}, {"rdp": {"user": " ", "password": {"is": "x"}}}, {"rdp": {"user": "a", "port": 0, "password": {"is": "x"}}},
                 {"vms": [{"id": "a", "name": "a", "domain": "a", "rdp": {"password": {"is": "x"}}}]}, {"vms": [{"id": "a", "name": "a", "domain": "a", "rdp": {"user": "a", "password": {"from": {"store": "s", "path": "nothing"}}}}]},
                 {"screen": {"password": {"from": {"store": "s", "path": "nothing"}}}}):
        d.ask("save_machine", machine={**ATLAS, "id": "bad", **more})
        d.ask("try_machine", machine={**ATLAS, "id": "bad", **more})
    d.ask("save_machine", "without a name", machine={"id": "x"})
    for name in ("odd", "locked", "nobody"):
        d.quiet("remove_machine", machine=name)
    d.looked("two are left")
    d.notes("nothing new", sort=True)


def tried(d):
    for target in ("anna@atlas", "far", "locked", "odd"):
        d.ask("try_machine", machine={**FULL, "id": "atlas", "ssh": {"target": target}, "screen": {"password": "kept"}})
        d.notes("tried " + target, sort=True)


def is_look(it):
    # The script is what a look into Windows gave to its shell.
    if it.get("script") == "sh -s" or "Win32_OperatingSystem" in it.get("script", ""):
        return True
    return it.get("read", "").startswith(("export LC_ALL=C\necho", "export LC_ALL=C\nfor")) or it.get("ssh", [""])[-1].startswith("powershell")


def without(machines, *keys):
    return [{key: it[key] for key in it if key not in keys} for it in machines]


def acts(d):
    d.ask("machine_act", machine="nobody", act="look")
    d.ask("machine_act", machine="atlas", act="look")
    d.notes("looked", sort=True, looks=False)
    d.ask("machine_act", machine="far", act="wake")
    for vm, act in (("win", "start"), ("win", "shut_down"), ("win", "power_off"), ("win", "reboot"), ("gone", "reboot"), ("gone", "start"), ("stuck", "start"), ("nobody", "start")):
        d.ask("machine_act", machine="atlas", act={"vm": {"vm": vm, "act": act}})
        d.notes("%s %s" % (act, vm), sort=True, looks=False)
    d.ask("machine_act", machine="far", act="restart")
    d.ask("machine_act", machine="atlas", act="shut_down")
    d.ask("machine_act", machine="atlas", act="restart")
    d.notes("both", sort=True, looks=False)
    # It is woken here, and nowhere else.
    ear = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    ear.bind(("127.0.0.1", 0))
    ear.settimeout(5)
    d.ear = ear.getsockname()[1]
    d.quiet("save_machine", machine={**FULL, "id": "near", "vms": [], "wake": {**FULL["wake"], "port": ear.getsockname()[1]}})
    d.looked("one more")
    d.notes("a look at it", sort=True, looks=False)
    before = time.perf_counter()
    answer = d.quiet("machine_act", machine="near", act="wake")
    d.said.append(("woken", [[ear.recv(200).hex() for _ in range(3)], 4 < time.perf_counter() - before < 8, [without(answer["ok"]["machines"], "seen")]]))
    d.quiet("remove_machine", machine="near")
    d.notes("woken", looks=False)


BOB = {"id": "bob", "name": "Bob", "domain": "bob", "guest": {"windows": True, "user": "bob"}, "names": ["rob"], "memory": 4096, "cpus": 2}


def copies(d):
    """Virtual machines made from a template."""
    def act(what, **it):
        d.ask("machine_act", what, machine="lab", act=it)
        d.notes(what, sort=True, looks=False)

    for more in ({"templates": [{**BOB, "names": ["Rob"]}]}, {"templates": [{**BOB, "memory": 5}]}, {"templates": [{**BOB, "least": 4097}]}, {"templates": [BOB, BOB]}, {"templates": [{**BOB, "domain": "-b"}]}, {"keeps": 9000000}, {"agents": {"most_memory": 5}}):
        d.ask("save_machine", machine={**ATLAS, "id": "bad", **more})
    lab = {**ATLAS, "id": "lab", "name": "Lab", "ssh": {"target": "lab"}, "templates": [BOB], "keeps": 512, "vms": [{"id": "bob", "name": "B", "domain": "bob"}, {"id": "builder", "name": "Builder", "domain": "builder"}]}
    d.quiet("save_machine", machine=lab)
    d.looked("with a template")
    d.notes("a template", sort=True, looks=False)
    act("of nothing", copy={"template": "eve"})
    act("a bad name", copy={"template": "bob", "name": "a b"})
    act("a name that is taken", copy={"template": "bob", "name": "WIN11"})
    act("too small", copy={"template": "bob", "memory": 5})
    d.plays(make=[61, "9 MB are needed and 5 MB are free\n"])
    act("no room", copy={"template": "bob"})
    d.plays(make=[1, "error: it broke\n"])
    act("broken", copy={"template": "bob"})
    d.plays(make=[63, "it is there\n"])
    act("somebody else has the name", copy={"template": "bob"})
    d.plays()
    act("made", copy={"template": "bob"})
    act("all names are taken", copy={"template": "bob", "name": "rob"})
    act("a template in use", vm={"vm": "bob", "act": "start"})
    d.quiet("save_machine", machine=lab)
    d.looked("a window did not know it")
    d.notes("it is still there", sort=True, looks=False)
    act("started", vm={"vm": "rob", "act": "start"})
    d.plays(start=[61, "no room\n"])
    act("no room to start", vm={"vm": "rob", "act": "start"})
    d.plays(resize=[64, "it runs\n"])
    act("it runs", resize={"vm": "rob", "memory": 2048, "cpus": 1})
    d.plays()
    act("resized", resize={"vm": "rob", "memory": 2048, "cpus": 1})
    # What it shares with others changes at once, also while it runs.
    act("shares", resize={"vm": "rob", "memory": 2048, "cpus": 1, "least": 1024, "now": 1536, "reserved": True})
    act("all of it", resize={"vm": "rob", "memory": 2048, "cpus": 1, "now": 2048})
    act("keeps more than all", resize={"vm": "rob", "memory": 2048, "cpus": 1, "least": 4096})
    act("has too little", resize={"vm": "rob", "memory": 2048, "cpus": 1, "now": 512})
    # Another one needs memory that this one does not.
    d.plays(make=[69, "gives|rob|2048|1024\r\n"], named="EVE")
    act("others could give some", copy={"template": "bob", "name": "eve"})
    d.plays(make=[61, "needs|rob|2048|1900\n9 MB are needed and 5 MB are free\n"])
    act("others need theirs", copy={"template": "bob", "name": "eve", "share": True})
    d.plays(start=[69, "gives|rob|2048|1024\n"])
    act("the same at a start", vm={"vm": "rob", "act": "start"})
    d.plays()
    act("started beside others", vm={"vm": "rob", "act": "start_sharing"})
    act("one that is no copy", vm={"vm": "builder", "act": "start_sharing"})
    act("nothing starts any more", vm={"vm": "builder", "act": "power_off"})
    d.plays(host="vm|rob|shut off\n")
    act("off again", vm={"vm": "rob", "act": "power_off"})
    # It gets back what it gave up.
    d.plays(host="vm|rob|running\ndom|1|Domain: 'rob'\ndom|1|balloon.current=1048576\n")
    d.given_back("it has all of it again")
    d.plays()
    act("resized to nothing", resize={"vm": "rob", "memory": 2, "cpus": 1})
    act("no copy", resize={"vm": "bob", "memory": 2048, "cpus": 1})
    act("not a copy", delete={"vm": "bob", "unsaved": True})
    d.plays(work="work|C:\\c\r\nlooked\r\n")
    for moved in ({"folder": "C:\\it's", "head": "0123456789abcdef" * 3}, {"folder": "C:\\a", "head": "'; no commit"}):
        act("its work moved", delete={"vm": "rob", "moved": moved})
    d.plays(work="work|C:\\a b\r\nwork|C:\\c\r\nlooked\r\n")
    act("work is left", delete={"vm": "rob"})
    d.plays(work="")
    act("nobody can look", delete={"vm": "rob", "unsaved": False})
    d.plays(delete=[65, "not a copy\n"])
    act("it is not one there", delete={"vm": "rob", "unsaved": True})
    d.plays()
    act("deleted", delete={"vm": "rob"})
    d.quiet("remove_machine", machine="lab")
    d.notes("gone", looks=False)


def here(d):
    d.ask("vms")
    d.notes("all of them", sort=True, looks=False)
    for act in ("start", "shut_down", "reboot", "power_off", {"snapshot": {"name": "a b"}}, {"revert": {"snapshot": "clean"}}, {"delete_snapshot": {"snapshot": "clean"}}, {"revert": {"snapshot": "--force"}}, {"snapshot": {"name": ""}}):
        d.ask("vm_act", vm="builder", act=act)
        d.notes("done", sort=True, looks=False)
    for name in ("", "-a", "a\nb\t\"\u001b\\", "ä b"):
        d.ask("vm_act", vm=name, act="start")
    d.plays(virsh=["start", "error: error: Domain is already active\n\n"])
    d.ask("vm_act", "refused", vm="builder", act="start")
    d.plays(virsh=["all", "error: failed to connect to the hypervisor\nerror: no\n"])
    d.ask("vms", "refused")
    d.ask("watch_screen", "refused", vm="builder", channel=40)
    d.ask("watch_screen", "taken by one that failed", vm="builder", channel=40)
    d.ask("unwatch_screen", channel=40)
    d.plays()


def served(listener, words):
    """A screen on this computer, which only the window understands."""
    def serve():
        while True:
            try:
                it, _ = listener.accept()
            except OSError:
                return
            it.sendall(b"RFB 003.008\n")
            while data := it.recv(65536):
                words.append(data)
                if b"end" in data:
                    break
                it.sendall(data.upper())
            it.close()
    threading.Thread(target=serve, daemon=True).start()


def screens(d):
    listener, words = socket.create_server(("127.0.0.1", 0)), []
    served(listener, words)
    d.plays(port=listener.getsockname()[1])

    def got(channel, length, what):
        d.wait(lambda: sum(map(len, d.shown.get(channel, []))) >= length, "%s: %d bytes for %d" % (what, length, channel))
        data = b"".join(d.shown[channel])
        d.said.append((what, [len(data), data[:80].decode("latin-1"), hashlib.sha256(data).hexdigest(), d.shown[channel][-1] == b""]))

    def ended(channel, what):
        d.wait(lambda: d.shown.get(channel, [1])[-1] == b"", what)
        got(channel, 0, what)

    d.ask("watch_screen", vm="builder", channel=20)
    got(20, 12, "a screen here")
    d.client.send(b"abc", 20)
    got(20, 15, "it answers")
    d.ask("watch_screen", "twice", vm="builder", channel=20)
    d.ask("hold_screen", channel=20, held=True)
    d.client.send(b"end", 20)
    ended(20, "the server hung up")
    d.client.send(b"more", 20)
    d.ask("watch_screen", "still taken", vm="builder", channel=20)
    d.ask("unwatch_screen", channel=20)
    d.ask("watch_screen", "again", vm="builder", channel=20)
    got(20, 24, "a screen here again")
    d.client.send(b"", 20)
    d.ask("watch_screen", "after an empty frame", vm="builder", channel=20)
    d.ask("watch_screen", "the control channel", vm="builder", channel=0)
    for name in ("win11", "odd", "off", "-x"):
        d.ask("watch_screen", vm=name, channel=21)
        d.ask("unwatch_screen", channel=21)
    d.ask("unwatch_screen", channel=99)
    d.ask("hold_screen", channel=99, held=False)
    d.said.append(("what the server heard", b"".join(words).decode()))
    listener.close()
    d.notes("virsh was asked", sort=True, looks=False)
    answered = b"RFB 003.008\n\x01"
    # The machine's own screen asks for a password, and so does that of a virtual machine.
    for channel, vm in ((30, None), (31, "win"), (32, "build"), (33, "plain"), (34, "gone")):
        d.ask("watch_machine_screen", machine="atlas", vm=vm, channel=channel)
        got(channel, 29, "the first words")
        d.notes("the way to it", sort=True, looks=False)
        d.client.send(answered[:5], channel)
        d.client.send(answered[5:] + b"hey", channel)
        got(channel, 32, "it answers")
    d.ask("hold_screen", channel=30, held=True)
    d.ask("hold_screen", channel=31, held=True)
    d.ask("hold_screen", channel=31, held=True)
    # Much at once, while nobody reads.
    d.client.send(b"B", 30)
    got(30, 32 + (8 << 20), "a lot")
    d.client.send(b"xE", 30)
    ended(30, "it is over")
    for channel in (30, 31, 32, 33, 34):
        d.ask("unwatch_screen", channel=channel)
    d.ask("watch_machine_screen", "of nobody", machine="nobody", vm=None, channel=35)
    d.ask("watch_machine_screen", "of nobody there", machine="atlas", vm="nobody", channel=36)
    d.ask("watch_machine_screen", "that was not found", machine="far", vm=None, channel=37)
    d.ask("watch_machine_screen", "that cannot be reached", machine="far", vm="a", channel=38)
    d.notes("nothing", sort=True, looks=False)
    asked = {}
    for port in (5902, 5903, 5904, 5906, 5907, 5908, 5909):
        d.quiet("save_machine", machine={**ATLAS, "id": "p%d" % port, "ssh": {"target": "me@p"}, "screen": {"host": "10.0.0.9", "port": port, "password": {"is": "secret pass"} if port != 5908 else "none"}})
        asked[port] = d.send("watch_machine_screen", machine="p%d" % port, vm=None, channel=port)
    for port, id in asked.items():
        d.wait(lambda: id in d.answers, "the screen at %d is answered" % port)
        d.said.append(("a screen at %d" % port, d.answers[id]))
        d.quiet("unwatch_screen", channel=port)
        d.quiet("remove_machine", machine="p%d" % port)
    d.notes("many", sort=True, looks=False)


def desktops(d):
    """What a window draws itself over RDP: how it signs in, and a connection that nobody spoke on yet."""
    def vm(id, **more):
        return {"id": id, "name": id, "domain": id, "guest": {"windows": True, "user": "bob", "address": "10.0.0.8"}, **more}

    copy = {"template": "bob", "made": 5, "memory": 4096, "cpus": 2}
    unaddressed = {**vm("far"), "guest": {"windows": True, "user": "bob"}}
    vms = [unaddressed, vm("own"), vm("new", copy=copy), vm("ready", copy={**copy, "ready": True}), {"id": "linux", "name": "l", "domain": "l", "guest": {"user": "me", "address": "10.0.0.9"}}, {"id": "bare", "name": "b", "domain": "b"}]
    d.quiet("save_machine", machine={**ATLAS, "id": "desk", "name": "Desk", "vms": vms})
    d.notes("a look at it", sort=True, looks=False)
    for id in ("own", "new", "bare", "nobody"):
        d.ask("open_desktop", machine="desk", vm=id)
    d.ask("open_desktop", "of nobody", machine="nobody", vm=None)
    for id in ("far", "own", "new", "ready", "linux", "bare", "nobody", None):
        d.ask("way_in", machine="desk", vm=id)
    d.ask("way_in", "of nobody", machine="nobody", vm=None)
    for said in ("", "port|x\nuser|a\nword|b\n", "port|3390\nuser|anna\nword|a|b c\n"):
        d.plays(desktop=[said])
        d.ask("open_desktop", "a server here", machine="desk", vm=None)
        d.ask("open_desktop", "a server inside", machine="desk", vm="linux")
    for refused in (["", 1, "it is short\r\n"], ["user|bob\r\n"]):
        d.plays(lets_in=refused)
        d.ask("open_desktop", "it lets nobody in", machine="desk", vm="ready")
    d.plays()
    d.ask("open_desktop", "let in", machine="desk", vm="ready")
    d.ask("open_desktop", "known", machine="desk", vm="ready")
    d.notes("asked for", sort=True, looks=False)
    veiled = [it["machine"] for it in d.quiet("machines", watched=False)["ok"]["machines"] if it["machine"]["id"] == "desk"][0]
    d.said.append(("no window sees it", veiled))
    d.quiet("save_machine", machine=veiled)
    d.ask("open_desktop", "still known", machine="desk", vm="ready")
    d.said.append(("the file", [it for it in json.load(open(os.path.join(d.data, "machines.json"), encoding="utf-8")) if it["id"] == "desk"]))

    # Their own Windows, with what they entered. Into the last one nobody gets, so it is reached from its machine.
    word = {"password": {"is": "theirs"}}
    theirs = [{**vm("inside"), "rdp": word}, {**vm("named"), "rdp": {**word, "user": "DESK\\eve ü", "port": 3390}}, {**vm("both", copy={**copy, "ready": True}), "rdp": word}, {"id": "win", "name": "w", "domain": "win11", "rdp": {**word, "user": "eve@example.com"}}, {"id": "bare", "name": "b", "domain": "b", "rdp": {**word, "user": "eve"}}]
    d.quiet("save_machine", machine={**ATLAS, "id": "desk2", "name": "Desk 2", "ssh": {"target": "me@far@atlas"}, "rdp": word, "vms": theirs})
    def seen(what):
        # Others may be about to start or not any more.
        d.quiet("machines", watched=True)
        d.wait(lambda: "seen" in [it for it in d.quiet("machines", watched=False)["ok"]["machines"] if it["machine"]["id"] == "desk2"][0], what)

    seen("their own Windows was looked at")
    d.plays(lets_in=["port|3389\r\nuser|bob\r\nword|made\r\n"])
    d.notes("a look at theirs", sort=True, looks=False)
    for id in ("inside", "named", "both", "win", "bare", None):
        d.ask("open_desktop", "theirs", machine="desk2", vm=id)
    d.plays()
    veiled = [it["machine"] for it in d.quiet("machines", watched=False)["ok"]["machines"] if it["machine"]["id"] == "desk2"][0]
    d.said.append(("no window sees theirs", veiled))
    d.quiet("save_machine", machine=veiled)
    for id in ("named", None):
        d.ask("open_desktop", "theirs still", machine="desk2", vm=id)
    seen("their own Windows was looked at again")
    d.notes("asked for theirs", sort=True, looks=False)

    def got(channel, what, want):
        d.wait(lambda: b"".join(d.shown.get(channel, [])) == want and (want or d.shown.get(channel)), what)
        d.said.append((what, want.decode()))

    for channel, vm in ((50, None), (51, "ready"), (52, "linux")):
        d.ask("watch_desktop", machine="desk", vm=vm, port=3389, channel=channel)
        d.client.send(b"hello", channel)
        got(channel, "it answers", b"HELLO")
        d.notes("the way to it", sort=True, looks=False)
    d.ask("watch_desktop", "taken", machine="desk", vm=None, port=3389, channel=50)
    d.ask("hold_screen", channel=51, held=True)
    d.client.send(b"end", 50)
    d.wait(lambda: d.shown[50][-1] == b"", "it is over")
    for channel in (50, 51, 52):
        d.ask("unwatch_screen", channel=channel)
    d.ask("watch_desktop", "the control channel", machine="desk", vm=None, port=3389, channel=0)
    d.ask("watch_desktop", "of nobody", machine="nobody", vm=None, port=3389, channel=53)
    d.ask("watch_desktop", "of nobody there", machine="desk", vm="nobody", port=3389, channel=54)
    d.ask("watch_desktop", "nowhere", machine="desk", vm="bare", port=3389, channel=55)
    d.ask("watch_desktop", "from its machine", machine="desk2", vm="win", port=3389, channel=56)
    d.client.send(b"hello", 56)
    got(56, "it answers from its machine", b"HELLO")
    d.ask("unwatch_screen", channel=56)
    d.quiet("remove_machine", machine="desk")
    d.quiet("remove_machine", machine="desk2")
    d.notes("nothing more", sort=True, looks=False)


def forgotten(d):
    """Who reads a password from an account that is gone has none."""
    d.ask("secret_stores", change={"Keep": {"id": "", "name": "vault", "account": "acc"}})
    way = {"password": {"from": {"store": "vault", "path": "op://a/b/c"}}}
    d.quiet("save_machine", machine={**FULL, "screen": way, "vms": [{**VMS[0], "screen": way}, VMS[1]]})
    d.quiet("save_machine", machine={**ATLAS, "id": "read", "ssh": {"target": "a@far"}, "rdp": way, "vms": [{**VMS[3], "rdp": {**way, "user": "eve"}}]})
    d.said.append(("from a store", without(d.quiet("machines", watched=False)["ok"]["machines"], "seen", "vms_doing", "doing")))
    d.ask("secret_stores", change={"Remove": "vault"})
    d.said.append(("from none", without(d.quiet("machines", watched=False)["ok"]["machines"], "seen", "vms_doing", "doing")))


if __name__ == "__main__":
    base["main"](story)
