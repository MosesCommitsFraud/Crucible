"""Works in terminals of both daemons in the same way, and compares what they show.

    python terminals.py <crucibled.exe in Rust> <crucibled.exe in Blood> <folder with stand_in.rs built as claude.exe> <folder of its own> [part]

Windows only, needs Git, takes about a minute for all parts one after the other, and ends with 1 if something differs. Nothing is ever sent to a model.
The folder must be empty or not there.
"""
import ctypes
import json
import msvcrt
import os
import re
import struct
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
PART = sys.argv.pop() if len(sys.argv) > 5 else ""
turns = {"__name__": "turns", "__file__": os.path.join(HERE, "turns.py")}
exec(compile(open(turns["__file__"], encoding="utf-8").read(), "turns.py", "exec"), turns)
P, number = turns["P"], turns["number"]
T, LEFT, TREE = (number(2, at) for at in (1, 2, 3))
# What moves the cursor or changes how letters look. Both daemons may write the same screen in other ways.
SIGNS = re.compile(r"\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)|\x1b\[[0-?]*[ -/]*[@-~]|\x1b[()].|\x1b[=>78M]|[\x00-\x07\x0e\x0f]")


def terminal(at):
    return number(7, at)


def text_of(output):
    return " ".join(SIGNS.sub(" ", output.decode(errors="replace")).split())


class Window:
    """A client that shows terminals. It only reads what is there, so that it can write at any time."""

    def __init__(self, d):
        self.d, self.client = d, d.space["Client"]()
        self.handle = msvcrt.get_osfhandle(self.client.pipe.fileno())
        self.asked, self.views, self.lists, self.answers = 0, {}, [], {}

    def read(self, seconds=0.0):
        """One frame, if one comes in time."""
        end = time.perf_counter() + seconds
        there = ctypes.c_ulong(0)
        while True:
            if not ctypes.windll.kernel32.PeekNamedPipe(ctypes.c_void_p(self.handle), None, 0, None, ctypes.byref(there), None):
                raise RuntimeError(self.d.name + " hung up")
            if there.value >= 8:
                break
            if time.perf_counter() > end:
                return False
            time.sleep(0.001)
        length, channel = struct.unpack("<II", self.client.read(8))
        payload = self.client.read(length)
        if channel == 0:
            message = json.loads(payload)
            if message["message"] == "response":
                self.answers[message["id"]] = message
            if message["message"] == "terminals":
                self.lists.append([{**it, "title": usual(it["title"])} for it in message["terminals"]])
            return True
        view = self.views.setdefault(channel, {"size": None, "starts": 0, "output": b""})
        if payload[0] in (1, 2):
            view["size"] = struct.unpack("<HH", payload[1:5])
        if payload[0] == 1:
            view["starts"] += 1
            view["output"] = payload[5:]
        if payload[0] == 0:
            view["output"] += payload[1:]
        return True

    def until(self, what, why, seconds=12):
        end = time.perf_counter() + seconds
        while not what():
            if not self.read(0.02) and time.perf_counter() > end:
                raise RuntimeError("%s: waited in vain until %s, and has %s" % (self.d.name, why, [self.lists[-1:], {key: (it["size"], text_of(it["output"])[-600:]) for key, it in self.views.items()}]))

    def rests(self, seconds=0.4):
        while self.read(seconds):
            pass

    def ask(self, call, **more):
        self.asked += 1
        self.client.send({"id": self.asked, "call": call, **more})
        self.until(lambda: self.asked in self.answers, "%s is answered" % call)
        answer = self.answers.pop(self.asked)
        self.answer = {key: answer[key] for key in ("ok", "err") if key in answer}
        return answer.get("ok")

    def tell(self, call, **more):
        self.ask(call, **more)
        answer = self.answer
        self.d.said.append(("%s %s" % (call, json.dumps(self.d.even(more))), answer))
        return answer.get("ok")

    def frame(self, channel, payload):
        self.client.write(struct.pack("<II", len(payload), channel) + payload)

    def type(self, channel, text):
        self.frame(channel, b"\0" + text.encode())

    def size(self, channel, columns, rows):
        self.frame(channel, b"\2" + struct.pack("<HH", columns, rows))

    def open(self, at, place, columns=100, rows=30, **more):
        return self.tell("open_terminal", terminal=terminal(at), place=place, columns=columns, rows=rows, **more)

    def watch(self, at, channel):
        self.views.pop(channel, None)
        if self.tell("watch_terminal", terminal=terminal(at), channel=channel):
            self.until(lambda: self.views.get(channel, {}).get("starts"), "it is shown")

    def sees(self, channel, text, count=1):
        self.until(lambda: text_of(self.views[channel]["output"]).count(text) >= count, "%r is shown" % text)

    def ready(self, channel):
        """The shell waits for a command."""
        self.until(lambda: re.search(r">$", text_of(self.views[channel]["output"])), "the shell is ready")

    def look(self, at, why):
        """What a window sees that begins now."""
        self.rests()
        self.watch(at, 999)
        view = self.views[999]
        self.d.said.append(("the screen %s" % why, [view["size"], text_of(view["output"])]))
        self.tell("unwatch_terminal", channel=999)

    def list(self, why, what):
        self.until(lambda: self.lists and what(self.lists[-1]), why)
        # Ids of those that the daemon opened by itself are its own.
        self.d.said.append(("the list once " + why, sorted(self.lists[-1], key=lambda it: (it["title"], it["id"]))))


class Daemon(turns["Daemon"]):
    def __init__(self, name, program):
        # Folders of the same length, or their screens would break lines elsewhere.
        super().__init__({"rust": "rusty"}.get(name, name), program)

    def even(self, it, key=""):
        if isinstance(it, str):
            it = re.sub(r"[A-Za-z]:\\[^<>|\"]*?\\%s\\(work|data|home)" % self.name, r"<\1>", it)
            it = re.sub(r"\[Version [0-9.]+\]", "[Version]", it)
        return super().even(it, key)


def usual(title):
    """Windows puts this before every title when the tests run as an administrator, and then the daemon does not see that it is only the shell."""
    ours = title.removeprefix("Administrator:")
    return title if ours == title else "cmd" if ours.lower().endswith("\\cmd.exe") else ours.strip()


def one(at):
    return lambda all: any(it["id"] == terminal(at) for it in all)


def titled(at, title):
    return lambda all: any(it["id"] == terminal(at) and it["title"] == title for it in all)


def count(number):
    return lambda all: len(all) == number


THREAD, PROJECT, MACHINE = {"in": "thread", "thread": T}, {"in": "project", "project": P}, {"in": "machine"}


def begun(d):
    d.begin()
    d.run(command="add_project", id=P, name="One", root=d.work)
    d.run(command="trust_project", project=P, trusted=True)
    actions = [{"name": "Say", "command": "echo said by an action"}, {"name": "While", "command": "echo while it lasts", "ends": True},
               {"name": "Beside", "command": "echo beside in %CRUCIBLE_WORKTREE%", "on_worktree": True},
               {"name": "Last", "command": "echo last in %CRUCIBLE_PROJECT%> ..\\last.txt", "on_settle": True}]
    d.run(command="set_actions", project=P, actions=actions)
    for it in (T, LEFT):
        d.run(command="create_thread", id=it, project=P, account="claude", workdir=d.work)
    w = Window(d)
    w.tell("programs")
    w.tell("last_storage")
    w.client.send({"id": 900000, "call": "subscribe"})
    w.until(lambda: 900000 in w.answers and w.lists, "it subscribed")
    return w


def refusals(d, w):
    w.open(1, {"in": "thread", "thread": number(2, 77)})
    w.open(1, {"in": "project", "project": number(1, 77)})
    w.open(1, MACHINE, program="nothing")
    w.open(1, PROJECT, action="nothing")
    w.open(1, MACHINE, action="Say")
    w.tell("watch_terminal", terminal=terminal(1), channel=3)
    w.tell("watch_terminal", terminal=terminal(1), channel=0)
    w.tell("close_terminal", terminal=terminal(1))
    w.tell("unwatch_terminal", channel=3)


def shell(d, w):
    refusals(d, w)
    w.open(1, THREAD, 100, 30)
    w.open(1, PROJECT, 50, 10)
    w.watch(1, 5)
    w.ready(5)
    w.look(1, "at first")
    w.type(5, "echo %CRUCIBLE_PROJECT% [%CRUCIBLE_WORKTREE%] %TERM% %COLORTERM% [%TERM_PROGRAM%]\r")
    w.sees(5, "truecolor [")
    w.look(1, "with the environment")
    w.type(5, "title Hello there\r")
    w.list("it has a title", titled(1, "Hello there"))
    w.type(5, "echo \u00e4\u00f6\u00fc \u6f22\u5b57 \U0001f600\r")
    w.sees(5, "\u6f22", 2)
    w.look(1, "with letters from everywhere")
    # The window that was typed in last says how large it is.
    w.size(5, 90, 20)
    w.until(lambda: w.views[5]["size"] == (90, 20), "it has another size")
    other = Window(d)
    other.watch(1, 8)
    other.size(8, 60, 15)
    other.rests()
    d.said.append(("the size while another looks", [w.views[5]["size"], other.views[8]["size"]]))
    other.type(8, "cls\r")
    other.until(lambda: other.views[8]["size"] == (60, 15), "the other counts")
    w.until(lambda: w.views[5]["size"] == (60, 15), "the first follows")
    other.rests()
    other.type(8, "mode con | more +2\r")
    other.rests()
    w.look(1, "in the size of the other")
    other.client.close()
    w.until(lambda: w.views[5]["size"] == (90, 20), "the first has its size again")
    w.look(1, "in its size again")
    d.said.append(("how many there are", w.ask("status")["terminals"]))
    w.type(5, "exit 3\r")
    w.rests()
    w.tell("close_terminal", terminal=terminal(1))
    w.list("it is closed", count(0))


def ends(d, w):
    w.open(1, MACHINE)
    w.watch(1, 1)
    w.ready(1)
    w.type(1, "exit 3\r")
    w.list("it failed at once", lambda all: all and all[0]["ended"])
    w.look(1, "of one that ended")
    w.type(1, "nobody hears this\r")
    w.open(2, PROJECT)
    w.watch(2, 2)
    w.ready(2)
    w.look(2, "of a project")
    w.type(2, "exit\r")
    w.list("the other one ended well", lambda all: len(all) == 1)
    w.open(3, PROJECT, program="git-bash")
    w.watch(3, 3)
    w.sees(3, "$")
    w.type(3, "echo $CRUCIBLE_PROJECT-$TERM; pwd\r")
    w.sees(3, "xterm-256color")
    time.sleep(3)
    w.type(3, "exit 4\r")
    w.list("one that lasted failed", lambda all: len(all) == 1)
    w.open(4, THREAD, action="Say")
    w.watch(4, 4)
    w.sees(4, "said by an action", 2)
    w.look(4, "of an action")
    w.open(5, {"in": "thread", "thread": LEFT}, action="While")
    w.open(6, {"in": "thread", "thread": LEFT})
    w.open(7, PROJECT)
    w.watch(6, 6)
    w.ready(6)
    # What a shell is called comes a moment after it.
    w.list("there are five", lambda now: count(5)(now) and all(it.get("title") for it in now))
    d.run(command="set_state", thread=LEFT, state="settled")
    w.list("a thread is done", count(4))
    d.run(command="set_state", thread=LEFT, state="archived")
    w.list("a thread is gone", count(3))
    d.run(command="set_state", thread=T, state="settled")
    d.run(command="set_state", thread=T, state="archived")
    w.list("both are gone", count(2))
    d.run(command="remove_project", project=P)
    w.list("the project is gone", count(1))


def alone(d, w):
    """What begins by itself with a worktree, and with the end of its thread."""
    d.run(command="create_thread", id=TREE, project=P, account="claude", workdir="", branch="crucible/one")
    d.send(TREE, "write a.txt in the worktree")
    w.list("the worktree is ready", count(1))
    at = w.lists[-1][0]["id"]
    w.ask("watch_terminal", terminal=at, channel=1)
    w.until(lambda: 1 in w.views, "it is shown")
    w.sees(1, "beside in", 2)
    w.rests()
    d.said.append(("the screen of what runs beside", text_of(w.views[1]["output"])))
    d.run(command="set_state", thread=TREE, state="settled")
    last = os.path.join(d.data, "worktrees", "last.txt")
    w.until(lambda: os.path.exists(last) and os.path.getsize(last), "the last action ran")
    w.list("only the first is left", count(1))
    d.said.append(("what it wrote", open(last).read()))


def much(d, w):
    """More than anybody can read."""
    d.write("much.txt", "".join("line %06d with some more words in it\n" % at for at in range(60000)))
    w.open(1, THREAD, 100, 30)
    w.watch(1, 1)
    w.ready(1)
    slow = Window(d)
    slow.watch(1, 2)
    slow.rests(0.1)
    w.type(1, "type much.txt & echo the end of it\r")
    w.until(lambda: b"the end of it" in w.views[1]["output"][-3000:] and re.search(r">$", text_of(w.views[1]["output"][-3000:])), "all of it came", 40)
    w.look(1, "after very much")
    slow.rests()
    d.said.append(("what the slow one sees", [slow.views[2]["starts"] > 1, text_of(slow.views[2]["output"])[-1500:]]))


def again(d, w):
    """The next daemon goes on with them."""
    w.open(1, THREAD, 100, 30)
    w.watch(1, 1)
    w.ready(1)
    w.type(1, "title Mine\r")
    w.type(1, "echo this stays\r")
    w.sees(1, "this stays", 2)
    w.open(2, {"in": "thread", "thread": LEFT}, 80, 24)
    w.open(3, MACHINE, 80, 24)
    w.open(4, MACHINE, 80, 24, program="cmd")
    w.list("all are there", lambda all: [it["title"] for it in all] == ["Mine", "cmd", "cmd", "cmd"])
    w.rests()
    w.tell("close_terminal", terminal=terminal(3))
    w.list("one is closed", count(3))
    d.run(command="set_state", thread=LEFT, state="archived")
    w.list("another one is gone", count(2))
    d.end()
    d.begin()
    w = Window(d)
    w.client.send({"id": 900000, "call": "subscribe"})
    w.list("it began again", count(2))
    w.watch(1, 1)
    w.ready(1)
    w.look(1, "that came back")
    w.type(1, "echo it goes on in %CRUCIBLE_PROJECT%\r")
    w.sees(1, "it goes on", 2)
    w.look(1, "that goes on")
    d.said.append(("how many there are", w.ask("status")["terminals"]))


def entrance(d, w):
    """The user signs in to an account in a terminal, which is gone after that."""
    own = "other-login"
    w.ask("check_accounts")
    w.ask("add_account", provider="claude", name="Other", account=own)
    # The same stand-in in the place of Codex, which signs in from another computer in another way.
    coder = "other-coder"
    w.ask("add_account", provider="codex", name="Coder", account=coder, setup={"program": os.path.join(sys.argv[3], "claude.exe")})
    w.open(1, MACHINE, login="nobody")
    w.open(1, MACHINE, login="nobody", server="files")
    w.open(1, MACHINE, login="muse")
    w.open(1, MACHINE, login="opencode", server="files")
    for at, more in enumerate(({"login": "claude"}, {"login": "claude", "server": "files"}, {"login": own}, {"login": "codex"}, {"login": coder}, {"login": coder, "afar": True}, {"login": own, "afar": True}, {"login": "codex", "server": "files"}), 2):
        w.open(at, MACHINE, 180, 12, **more)
        if "err" in w.answer:
            continue
        w.watch(at, at)
        w.sees(at, "and then?")
        screen = text_of(w.views[at]["output"])
        d.said.append(("the screen of a way in", screen))
        w.list("one is there", lambda all: len(all) == 1)
        w.type(at, "done\r")
        w.list("it is gone", lambda all: not all)


PARTS = {"entrance": entrance, "shell": shell, "ends": ends, "alone": alone, "much": much, "again": again}


def story(d):
    PARTS[PART](d, begun(d))
    d.end()


def every_part():
    """Each in a folder of its own, two at a time: the consoles of Windows are what takes so long."""
    folder, wrong, waiting = sys.argv[4], 0, list(PARTS)
    os.makedirs(folder, exist_ok=True)
    while waiting:
        both = [(it, subprocess.Popen([sys.executable, *sys.argv[:4], os.path.join(folder, it), it], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, encoding="utf-8", errors="replace")) for it in waiting[:2]]
        waiting = waiting[2:]
        for name, it in both:
            said = it.communicate()[0]
            print("%s: %s" % (name, said.strip()))
            wrong += it.returncode != 0
    return 1 if wrong else 0


if __name__ == "__main__":
    turns["Daemon"], turns["story"] = Daemon, story
    sys.exit(turns["main"]() if PART else every_part())
