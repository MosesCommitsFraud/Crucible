"""Lets the agents of both daemons use machines and virtual machines by Crucible's own tools, and compares what they hear,
what `ssh` and `virsh` were asked, which mouse and keys a screen got, and the pictures.

    python machine_tools.py <crucibled.exe in Rust> <crucibled.exe in Blood> <folder with stand_in.rs built as claude.exe> <folder of its own>

Windows only, needs Git, takes about a minute, and ends with 1 if something differs. All three programs are stand-ins, and
are the only ones to be found besides Git and those of Windows. The folder must be empty or not there.
"""
import base64
import hashlib
import json
import os
import re
import shutil
import struct
import time
import zlib

HERE = os.path.dirname(os.path.abspath(__file__))
base = {"__name__": "together", "__file__": os.path.join(HERE, "together.py")}
exec(compile(open(base["__file__"], encoding="utf-8").read(), "together.py", "exec"), base)
P, number, agent = base["P"], base["number"], base["agent"]
EVERYTHING = {"see": True, "run": True, "power": True, "control": True, "copies": True}
BOB = {"id": "bob", "name": "Bob", "domain": "bob", "guest": {"windows": True, "user": "bob"}, "names": ["rob"], "memory": 4096, "cpus": 2}
VMS = [
    {"id": "win", "name": "Windows 11", "domain": "win11", "guest": {"windows": True, "user": "anna"}},
    {"id": "build", "name": "Builder", "domain": "builder", "guest": {"address": "10.0.0.7", "user": "me"}, "screen": {"inside": True, "port": 5912}},
    {"id": "plain", "name": "Plain", "domain": "plain", "guest": {"user": "me"}, "screen": {"port": 5909}},
    {"id": "gone", "name": "Gone", "domain": "gone", "screen": {"port": 5903}},
    {"id": "stuck", "name": "Stuck", "domain": "stuck", "guest": {"user": "me"}},
]
ATLAS = {"id": "atlas", "name": "Atlas", "ssh": {"target": "anna@atlas"}, "wake": {"mac": "00:00:5e:00:53:01", "broadcast": "127.0.0.1", "port": 9}, "screen": {"port": 5911, "password": {"is": "a secret"}}, "vms": VMS}


def pixels(path):
    """Of a PNG that Crucible wrote: its size and its rows of red, green and blue."""
    data = open(path, "rb").read()
    at, packed, head = 8, b"", None
    while at < len(data):
        length, kind = struct.unpack(">I4s", data[at:at + 8])
        body = data[at + 8:at + 8 + length]
        head = head or struct.unpack(">IIBBBBB", body)
        packed += body if kind == b"IDAT" else b""
        at += 12 + length
    width, height, depth, color = head[:4]
    assert (depth, color, head[6]) == (8, 2, 0), head
    raw, rows, before = zlib.decompress(packed), [], bytes(width * 3)
    for y in range(height):
        kind, row = raw[y * (width * 3 + 1)], bytearray(raw[y * (width * 3 + 1) + 1:(y + 1) * (width * 3 + 1)])
        for x in range(width * 3):
            left, up, corner = row[x - 3] if x > 2 else 0, before[x], before[x - 3] if x > 2 else 0
            guess = left + up - corner
            nearest = min((left, up, corner), key=lambda it: abs(guess - it))
            row[x] = (row[x] + (0, left, up, (left + up) // 2, nearest)[kind]) & 255
        rows.append(bytes(row))
        before = bytes(row)
    return width, height, rows


def looks_into_windows(line):
    """By what it runs there. What it was given to read may not be noted yet."""
    return line.startswith("powershell") and "Win32_OperatingSystem" in base64.b64decode(line.rsplit(" ", 1)[1]).decode("utf-16-le")


class Daemon(base["Daemon"]):
    def __init__(self, name, program):
        super().__init__(name, program)
        self.programs, self.noted = (os.path.join(agent["ROOT"], name + it) for it in ("-programs", "-noted"))
        os.makedirs(self.programs)
        os.makedirs(self.noted)
        for it in ("ssh.exe", "virsh.exe", "claude.exe"):
            shutil.copy(os.path.join(agent["STAND_IN"], "claude.exe"), os.path.join(self.programs, it))
        environment = self.space["ENVIRONMENT"]
        side = os.path.join(HERE, "machines_side.py")
        # Nothing but the stand-ins and Git.
        environment.update(PATH=self.programs + ";" + os.path.dirname(base["GIT"]), STAND_IN_SSH=side, STAND_IN_VIRSH=side, STAND_IN_NOTED=self.noted)
        environment.pop("LIBVIRT_DEFAULT_URI", None)
        windows = os.environ["SYSTEMROOT"]
        for it in ("ssh.exe", "virsh.exe"):
            for folder in (os.path.join(windows, "System32"), windows, os.path.dirname(base["GIT"])):
                assert not os.path.exists(os.path.join(folder, it)), folder

    def plays(self, **what):
        with open(os.path.join(self.noted, "plays~"), "w", encoding="utf-8") as file:
            json.dump(what, file)
        os.replace(os.path.join(self.noted, "plays~"), os.path.join(self.noted, "plays"))

    def notes(self, what):
        """What the stand-ins were asked, but for looks, since when they are due differs."""
        time.sleep(0.1)
        found = []
        for it in sorted(os.listdir(self.noted)):
            if it.endswith(".json"):
                found.append(json.load(open(os.path.join(self.noted, it), encoding="utf-8")))
                os.remove(os.path.join(self.noted, it))
        looks = [it for it in found if it.get("read", "").startswith(("export LC_ALL=C\necho", "export LC_ALL=C\nfor")) or it.get("script") == "sh -s" or "Win32_OperatingSystem" in it.get("script", "")]
        left = [it for it in found if it not in looks and not looks_into_windows(it.get("ssh", [""])[-1])]
        # What a screen was told has an order. Programs may run at the same time.
        programs = [it for it in left if {"ssh", "virsh", "script"} & set(it)]
        super().note(what, [it for it in left if it not in programs] + sorted(programs, key=json.dumps))

    def tool(self, tool, **arguments):
        """Uses it and notes what was asked for that."""
        return self.after(tool, self.use(self.one, tool, **arguments))

    def after(self, tool, said):
        self.notes("asked for " + tool)
        found = re.search(r"is in (.*\.png)\.", said["ok"]["text"]) if "ok" in said else None
        if found:
            width, height, rows = pixels(found[1])
            # A screen that was made smaller is not the same to the last bit.
            near = (lambda it: it) if width < 1600 else lambda it: it // 24 * 24 + 12
            some = [[near(it) for it in rows[y][x * 3 + 1:x * 3 + 3]] for y in (0, height // 2 - 2, height - 1) for x in range(6, width, 160)]
            super().note("the picture", [width, height, some, hashlib.sha256(b"".join(rows)).hexdigest() if width < 1600 else ""])
        return said

    def even(self, it, key=""):
        it = super().even(it, key)
        if isinstance(it, str):
            it = re.sub(r"(HostKeyAlias=crucible-\w+-\w+-)\d+", r"\1then", it)
            # The daemon in Rust says it in the language of Windows.
            it = re.sub(r"ssh: [^.\n]*\. \(os error", "ssh: … (os error", re.sub(r"(machine-\w+-)\d+\.png", r"\1now.png", it))
        return it

    def save(self, **more):
        self.ask("save_machine", machine={**ATLAS, **more})
        self.ask("machine_act", machine="atlas", act="look")
        self.notes("saved")


agent["Daemon"] = Daemon


def names(d, why):
    d.note("the tools " + why, [it for it in d.ask("own_tools", token=d.token(d.one))["ok"]["tools"] if it["name"].startswith("machine_") or it["name"] in ("list_vms", "vm_control")])


def story(d):
    try:
        whole(d)
    finally:
        d.told, d.said = [it for it in d.told if it[0] == "conversation"], d.heard + d.said


def whole(d):
    d.begin()
    d.run(command="add_project", id=P, name="One", root=d.work)
    d.run(command="trust_project", project=P, trusted=True)
    d.one = d.new(1)
    d.send(d.one, "Hello")
    d.token(d.one)
    # Only one that works can ask the user.
    d.begins(d.one, "hang", "running")
    names(d, "without machines")
    d.tool("machine_list")
    d.tool("machine_look", machine="atlas")
    d.save(agents={"see": True})
    d.ask("save_machine", machine={**ATLAS, "id": "own", "name": "Own", "ssh": {"target": "far"}})
    names(d, "to look")
    d.tool("machine_list")
    for more in ({"machine": "ATLAS"}, {"machine": "Own"}, {"machine": " atlas ", "vm": 5}, {}):
        d.tool("machine_look", **more)
    for tool in ("machine_run", "machine_read_file", "machine_write_file", "machine_wake", "machine_power", "machine_vm_power", "machine_use_screen", "machine_dance"):
        d.tool(tool, machine="atlas")
    d.asked("switch_tool_group", group="machines", on=False)
    names(d, "switched off")
    d.tool("machine_list")
    d.asked("switch_tool_group", group="machines", on=True)
    d.save(agents=EVERYTHING)
    names(d, "all of them")
    words(d)
    commands(d)
    files(d)
    turns(d)
    copies(d)
    pictures(d)
    here(d)
    notes(d)
    d.end()


def words(d):
    """What does not fit."""
    for more in ({"machine": 5}, {"command": None}, {"seconds": "5"}, {"seconds": -1}, {"seconds": 1.5}, {"command": "x", "folder": ["a"]}, {"command": " "}, {"command": "x", "vm": "nobody"}, {"command": "x", "vm": "gone"},
                 {"command": "x", "vm": {"a": 1}}, {"command": True}):
        d.tool("machine_run", **{"machine": "atlas", **more})
    for action in ("click", {}, {"type": "jump"}, {"type": 5}, {"type": "click"}, {"type": "click", "x": 1}, {"type": "click", "x": "1", "y": 1}, {"type": "click", "x": 1, "y": 1, "button": "none"}, {"type": "drag", "x": 1, "y": 1},
                   {"type": "drag", "x": 1, "y": 1, "to_x": 2}, {"type": "scroll", "x": 1, "y": 1, "dy": 1.5}, {"type": "scroll", "x": 1, "y": 1, "dx": 5000000000}, {"type": "type"}, {"type": "key"}, {"type": "wait"}, {"type": "wait", "ms": -5}):
        d.tool("machine_use_screen", machine="atlas", actions=[action])
    for actions in (None, [], "x", [{"type": "wait", "ms": 1}] * 51):
        d.tool("machine_use_screen", machine="atlas", actions=actions)
    for edits in ([{"new": "a"}], [{"old": "a"}], [{"old": 1, "new": "a"}], ["a"], "a", [], None):
        d.tool("machine_write_file", machine="atlas", path="notes.txt", edits=edits)
    for path in (None, "", " "):
        d.tool("machine_read_file", machine="atlas", path=path)


def commands(d):
    said = {"out": "ä line\r\n\r\n", "errors": "and a complaint\r\n", "code": 3}
    for vm in ({}, {"vm": "win"}, {"vm": "build"}, {"vm": "WINDOWS 11"}, {"vm": "plain"}, {"vm": "stuck"}):
        d.tool("machine_run", machine="atlas", command="play " + json.dumps(said), **vm)
    for vm in ({}, {"vm": "win"}):
        d.tool("machine_run", machine="atlas", command="play {}", folder="~/it's here", **vm)
        d.tool("machine_run", machine="atlas", command="play " + json.dumps({"out": "0123456789", "times": 20000, "errors": "e" * 102401}), folder="C:/a", **vm)
        d.tool("machine_run", machine="atlas", command="play " + json.dumps({"code": 255, "errors": "It is away\r\n"}), **vm)
        d.tool("machine_run", machine="atlas", command="play " + json.dumps({"code": 255, "out": "x"}), **vm)
    d.tool("machine_run", machine="atlas", command="play " + json.dumps({"sleeps": 9}), seconds=2)


def files(d):
    for vm in ({}, {"vm": "win"}):
        for name, more in (("notes.txt", {}), ("~/notes.txt", {"from": 2, "lines": 1}), ("it's/plain.txt", {"from": 0}), ("plain.txt", {"from": 9}), ("plain.txt", {"lines": 0}), ("none", {}), ("odd.bin", {}), ("large.bin", {}),
                           ("long.txt", {}), ("long.txt", {"from": 2})):
            d.tool("machine_read_file", machine="atlas", path=name, **more, **vm)
        for more in ({"path": "~/plain.txt", "text": "ä\n'it'"}, {"path": "full", "text": "x"}, {"path": "notes.txt", "text": "a", "edits": [{"old": "a", "new": "b"}]}, {"path": "notes.txt"}, {"path": "notes.txt", "edits": [{"old": "one\ntwo", "new": "1\n2"}, {"old": "three", "new": ""}]},
                     {"path": "plain.txt", "edits": [{"old": "b", "new": "c"}]}, {"path": "plain.txt", "edits": [{"old": "ä", "new": "a"}, {"old": "ä", "new": "a"}]}, {"path": "none", "edits": [{"old": "ä", "new": "a"}]}):
            d.tool("machine_write_file", machine="atlas", **more, **vm)


def turns(d):
    for more in ({}, {"act": "off"}, {"machine": "own", "act": "restart"}):
        d.tool("machine_power", **{"machine": "atlas", **more})
    d.after("no", d.no(d.one, "machine_power", machine="atlas", act="shut_down"))
    d.after("no", d.no(d.one, "machine_power", "Not now", machine="Atlas", act="restart", more=1))
    d.after("yes", d.yes(d.one, "machine_power", machine="atlas", act="restart"))
    d.tool("machine_list")
    for more in ({}, {"vm": "win"}, {"vm": "nobody", "act": "start"}, {"vm": "win", "act": "explode"}, {"vm": "win11", "act": "start"}, {"vm": "stuck", "act": "start"}):
        d.tool("machine_vm_power", machine="atlas", **more)
    d.after("no", d.no(d.one, "machine_vm_power", machine="atlas", vm="win", act="power_off"))
    for vm, act in (("win", "shut_down"), ("build", "reboot"), ("gone", "power_off"), ("stuck", "power_off")):
        d.after("yes", d.yes(d.one, "machine_vm_power", machine="atlas", vm=vm, act=act))
    d.ask("save_machine", machine={**ATLAS, "id": "bare", "name": "Bare", "wake": None, "agents": EVERYTHING})
    d.tool("machine_wake", machine="bare")
    d.tool("machine_wake", machine="atlas")
    d.ask("remove_machine", machine="bare")
    d.notes("one is gone")


def copies(d):
    d.tool("machine_vm_create", machine="atlas")
    d.save(agents={**EVERYTHING, "most_copies": 1, "most_memory": 8192}, templates=[BOB])
    d.tool("machine_list")
    for more in ({"template": "eve"}, {"memory": 9000}, {"memory": "8"}, {"memory": -1}, {"memory": 5000000000}, {"cpus": 0}, {"name": "a b"}, {"name": 5}, {"unsaved": 1}):
        d.tool("machine_vm_create", machine="atlas", **more)
    d.tool("machine_vm_create", machine="atlas", template="BOB", memory=2048)
    d.tool("machine_vm_create", machine="atlas", name="more")
    asked = {"machine": "atlas", "why": "It needs Windows.", "first": "Build it."}
    for more in ({"why": " "}, {"first": 5}, {"vm": "nobody"}, {"vm": "gone"}, {"template": "eve"}, {"vm": "win", "template": "bob"}, {"machine": "eve"}, {}, {"vm": "win"}, {"template": "BOB"}):
        d.tool("machine_continue_on", **{**asked, **more})
    d.run(command="onward", thread=d.one)
    d.tool("machine_list")
    d.tool("machine_vm_power", machine="atlas", vm="rob", act="power_off")
    for more in ({"vm": "win", "memory": 2048}, {"vm": "rob", "memory": 9000}, {"vm": "rob", "cpus": 3}, {}):
        d.tool("machine_vm_resize", machine="atlas", **more)
    # Others may give up memory for it.
    d.plays(start=[69, "gives|win11|8192|4096\ngives|odd|2048|1024\n"])
    d.tool("machine_vm_power", machine="atlas", vm="rob", act="start")
    d.tool("machine_vm_power", machine="atlas", vm="rob", act="start", share="yes")
    d.plays(start=[61, "needs|win11|8192|7000\nit is full\n"])
    d.tool("machine_vm_power", machine="atlas", vm="rob", act="start", share=True)
    d.plays()
    d.tool("machine_vm_power", machine="atlas", vm="rob", act="start", share=True)
    d.plays(host="vm|rob|running\ndom|1|Domain: 'rob'\ndom|1|balloon.current=1048576\n")
    d.tool("machine_look", machine="atlas")
    d.plays()
    d.tool("machine_look", machine="atlas")
    d.tool("machine_vm_delete", machine="atlas", vm="win")
    d.after("no", d.no(d.one, "machine_vm_delete", machine="atlas", vm="rob"))
    d.plays(work="work|C:\\a\r\nlooked\r\n")
    d.after("work", d.yes(d.one, "machine_vm_delete", machine="atlas", vm="rob"))
    d.after("yes", d.yes(d.one, "machine_vm_delete", machine="atlas", vm="Rob", unsaved=True))
    d.plays()
    d.tool("machine_list")
    d.save(agents=EVERYTHING)


def pictures(d):
    d.plays(display=10)
    # Small and large, by the machine and by its guest, and what libvirt sees of one without a screen of its own.
    for more in ({}, {"vm": "win"}, {"vm": "build"}, {"vm": "plain"}, {"vm": "gone"}, {"vm": "nobody"}):
        d.tool("machine_screenshot", machine="atlas", **more)
    every = [{"type": "move", "x": 10, "y": 10}, {"type": "click", "x": 1599, "y": 5.5}, {"type": "click", "x": 3, "y": 4, "button": "right", "double": True}, {"type": "drag", "x": 0, "y": 0, "to_x": 9999, "to_y": -4, "button": "middle"},
             {"type": "scroll", "x": 5, "y": 5, "dy": 3, "dx": -2}, {"type": "type", "text": "Aä€\r\n\t~"}, {"type": "key", "keys": "ctrl+shift+Esc"}, {"type": "key", "keys": "ctrl++"}, {"type": "wait", "ms": 50}]
    d.tool("machine_use_screen", machine="atlas", actions=every)
    d.tool("machine_use_screen", machine="atlas", vm="build", actions=[{"type": "key", "keys": "F5"}, {"type": "click", "x": 639, "y": 29}])
    for keys in ("", "a+b", "ctrl+nothing", "F13", "f05"):
        d.tool("machine_use_screen", machine="atlas", vm="win", actions=[{"type": "move", "x": 1, "y": 1}, {"type": "key", "keys": keys}])
    d.tool("machine_use_screen", machine="atlas", vm="gone", actions=every)
    uses = next(it for it in d.ask("machines", watched=False)["ok"]["machines"] if it["machine"]["id"] == "atlas")["agent_uses"]
    d.note("used by agents", sorted(uses, key=str))
    # The user has it.
    holder = d.space["Client"]()

    def asked(id, **more):
        holder.send({"id": id, **more})
        while True:
            length, channel = struct.unpack("<II", holder.read(8))
            data = holder.read(length)
            if channel == 0 and (answer := json.loads(data)).get("id") == id:
                return answer

    d.note("watched", asked(1, call="watch_machine_screen", machine="atlas", vm="build", channel=5))
    d.note("held", asked(2, call="hold_screen", channel=5, held=True))
    d.notes("watched")
    d.tool("machine_use_screen", machine="atlas", vm="build", actions=[{"type": "wait", "ms": 1}])
    d.tool("machine_screenshot", machine="atlas", vm="build")
    d.note("let go", asked(3, call="hold_screen", channel=5, held=False))
    # Over RDP the own screen of a Windows is locked meanwhile, but not that of a Linux.
    for channel, vm in ((6, "win"), (7, "build")):
        d.note("a desktop", asked(channel * 10, call="watch_desktop", machine="atlas", vm=vm, port=3389, channel=channel))
        d.tool("machine_screenshot", machine="atlas", vm=vm)
        d.note("held", asked(channel * 10 + 1, call="hold_screen", channel=channel, held=True))
        d.tool("machine_screenshot", machine="atlas", vm=vm)
        d.tool("machine_use_screen", machine="atlas", vm=vm, actions=[{"type": "wait", "ms": 1}])
        d.note("closed", asked(channel * 10 + 2, call="unwatch_screen", channel=channel))
        d.tool("machine_screenshot", machine="atlas", vm=vm)
    d.save(agents={**EVERYTHING, "see": False})
    d.tool("machine_use_screen", machine="atlas", vm="build", actions=[{"type": "wait", "ms": 1}])
    d.tool("machine_look", machine="atlas")
    d.tool("machine_list")
    d.tool("machine_screenshot", machine="atlas")


def here(d):
    """The virtual machines of this computer, which are the stand-in's."""
    names(d, "before the search")
    d.tool("list_vms")
    d.use(d.one, "find_tools", query="virtual machine")
    names(d, "after the search")
    d.tool("vm_control", vm="win11", act="start")
    d.asked("switch_tool_group", group="vm-control", on=True)
    d.use(d.one, "find_tools", query="vm")
    for more in ({}, {"vm": "win11", "act": "explode"}, {"vm": "win11", "act": "snapshot"}, {"vm": "win11", "act": "revert", "snapshot": " "}, {"vm": " win11 ", "act": "start"}, {"vm": "win11", "act": "snapshot", "snapshot": " a b "},
                 {"vm": "-x", "act": "start"}):
        d.tool("vm_control", **more)
    d.after("no", d.no(d.one, "vm_control", vm="win11", act="revert", snapshot="clean"))
    d.after("no", d.no(d.one, "vm_control", "Not now", vm="win11", act="power_off"))
    for more in ({"vm": "win11", "act": "revert", "snapshot": "clean"}, {"vm": "-x", "act": "power_off"}, {"vm": "win11", "act": "shut_down"}, {"vm": "win11", "act": "reboot"}):
        d.after("yes", d.yes(d.one, "vm_control", **more))
    d.plays(virsh=["all", "error: failed to connect\n"])
    d.tool("list_vms")
    d.tool("vm_control", vm="win11", act="start")
    d.plays()


def notes(d):
    """What the agent is told with each message."""
    d.save(agents=EVERYTHING)
    d.run(command="stop", thread=d.one)
    d.until(lambda: d.rests(d.one), "it stopped")
    for on in ({"machine": "atlas"}, {"machine": "atlas", "vm": "win"}, {"machine": "atlas", "vm": "build"}, {"machine": "atlas", "vm": "gone"}, {"machine": "atlas", "vm": "nobody"}, {"machine": "nobody"}, None):
        d.run(command="work_on", thread=d.one, on=on)
        d.send(d.one, "Where are you?")
    d.send(d.one, "And now?")
    d.run(command="work_on", thread=d.one, on={"machine": "atlas"})
    d.send(d.one, "/compact")
    d.save(agents={"see": True, "run": True})
    d.send(d.one, "Still?")
    d.save(agents={"see": True})
    d.send(d.one, "Still?")
    d.look(d.one)


if __name__ == "__main__":
    agent["main"](story)
