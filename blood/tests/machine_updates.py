"""Lets both daemons update the same templates, and compares what they say and what they asked `ssh` and `scp`.

    python machine_updates.py <crucibled.exe in Rust> <crucibled.exe in Blood> <folder with stand_in.rs built as ssh.exe> <folder of its own>

Windows only, takes about two minutes, and ends with 1 if something differs. The folder must be empty or not there.
"""
import os
import shutil
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
base = {"__name__": "machines", "__file__": os.path.join(HERE, "machines.py")}
exec(compile(open(base["__file__"], encoding="utf-8").read(), "machines.py", "exec"), base)
base["base"]["TIMES"].add("built")
BOB = {**base["BOB"], "renews": False}
COPY = {"id": "win", "name": "Win", "domain": "win11", "guest": {"windows": True, "user": "bob"}, "copy": {"template": "bob", "made": 5, "memory": 8192, "cpus": 2, "by_agent": False, "ready": True}}
LAB = {"id": "lab", "name": "Lab", "ssh": {"target": "lab", "port": 2222}, "templates": [BOB, {**BOB, "id": "tux", "name": "Tux", "domain": "tux", "guest": {"windows": False}}], "vms": [{"id": "bob", "name": "B", "domain": "bob"}, COPY],
       "wake": {"mac": "00:00:5E:00:53:01", "broadcast": "127.0.0.1", "port": 9}}
PARTS = {"crucible": ["new|Crucible|0.2.4|0.2.4\r\n"], "agents": ["same|Rust|1.2.3\r\nnew|Codex|1.0|1.1\r\n"], "programs": ["\ufeffsame|Git|2.5\r\nfailed|CMake|could not load it\r\n"],
         "system-said": ["busy|install 2\r\n", "new|An update (KB1)||\r\nfailed|Another|0x1\r\nrestart\r\n", "same|Windows|1.2\r\n"], "check": ["checked\r\n"]}
AWAY = [0, "", 255, "ssh: connect to host lab port 2222: Connection timed out\r\n"]


class Daemon(base["Daemon"]):
    def __init__(self, name, program):
        super().__init__(name, program)
        self.space["ENVIRONMENT"]["STAND_IN_SCP"] = os.path.join(HERE, "machines_side.py")
        shutil.copy(os.path.join(self.programs, "ssh.exe"), os.path.join(self.programs, "scp.exe"))
        # As if it were installed: the daemon runs from a copy and is told where all programs are.
        origin = self.space["ENVIRONMENT"]["CRUCIBLE_ORIGIN"] = os.path.join(base["base"]["ROOT"], name + "-origin")
        os.makedirs(origin)
        for it in ("crucible.exe", "crucibled.exe", "crucible-desktop.exe"):
            with open(os.path.join(origin, it), "w") as file:
                file.write("nobody starts this")

    def plays(self, **what):
        for it in os.listdir(self.noted):
            if it.startswith("count-"):
                os.remove(os.path.join(self.noted, it))
        super().plays(**what)

    def now(self):
        return self.quiet("machines", watched=False)["ok"]["machines"][0]

    def until(self, what, why, seconds=90):
        end = time.perf_counter() + seconds
        while not what(self.now()):
            assert time.perf_counter() < end, "%s: waited in vain until %s" % (self.name, why)
            time.sleep(0.1)

    def renewed(self, what):
        """How the update went, once it is over, and what was asked for it."""
        self.until(lambda it: "renewing" not in it, what)
        time.sleep(1)
        renewed = [it.get("renewed") for it in self.now()["machine"]["templates"]]
        assert "why" in renewed[0] or renewed[0]["built"] == int(os.stat(os.path.join(self.space["ENVIRONMENT"]["CRUCIBLE_ORIGIN"], "crucibled.exe")).st_mtime_ns // 1000000), "it says which Crucible it got"
        self.said.append((what, renewed))
        self.notes(what, sort=True, looks=False)


base["base"]["Daemon"] = Daemon


def story(d):
    d.begin()
    d.plays(parts=PARTS, up=["1", "1", "2"])
    d.quiet("save_machine", machine=LAB)
    d.looked("with a template")
    d.notes("before", sort=True, looks=False)

    def act(what, **it):
        answer = d.quiet("machine_act", machine="lab", act=it)
        d.said.append((what, answer.get("err")))

    act("no template", renew={"template": "eve"})
    act("not a Windows", renew={"template": "tux"})
    act("begun", renew={"template": "bob"})
    act("begun again", renew={"template": "bob"})
    act("nobody starts the template meanwhile", vm={"vm": "bob", "act": "start"})
    d.renewed("updated")
    d.quiet("save_machine", machine=LAB)
    d.said.append(("a window did not know it", [it.get("renewed") for it in d.now()["machine"]["templates"]]))
    d.plays(parts={**PARTS, "system-said": ["same|Windows|1\r\n"], "check": ["failed|Rust|it builds nothing\r\nfailed|git.exe|it does not start\r\nchecked\r\n"]}, up=["1"])
    act("begun", renew={"template": "bob"})
    d.renewed("something does not work any more")
    d.plays(renewal=[67, "bob is being updated already\n"])
    act("begun", renew={"template": "bob"})
    d.renewed("somebody else is on it")
    d.plays(scp=[1, "scp: no room\n"], up=["1"])
    act("begun", renew={"template": "bob"})
    d.renewed("nothing can be sent")
    for what, idle in (("woken and turned off again", [0, ""]), ("woken and needed by now", [68, "it is in use\n"])):
        d.plays(lab=AWAY)
        d.quiet("machine_act", machine="lab", act="look")
        d.notes("away", sort=True, looks=False)
        act("begun", renew={"template": "bob"})
        d.until(lambda it: it.get("renewing") == {"bob": "waking"}, "it is woken")
        d.plays(parts={**PARTS, "system-said": ["same|Windows|1\r\n"]}, up=["1"], idle=idle)
        d.renewed(what)
    d.end()


if __name__ == "__main__":
    base["base"]["main"](story)
