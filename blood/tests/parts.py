"""Lets a stand-in for Claude Code say more than a frame holds, and compares how both daemons hand a conversation out in parts.

    python parts.py <crucibled.exe in Rust> <crucibled.exe in Blood> <folder with stand_in.rs built as claude.exe> <folder of its own>

Windows only, takes about half a minute, and ends with 1 if something differs. Nothing is ever sent to a model. The
folder must be empty or not there.
"""
import hashlib
import json
import os

HERE = os.path.dirname(os.path.abspath(__file__))
base = {"__name__": "agent", "__file__": os.path.join(HERE, "agent.py")}
exec(compile(open(base["__file__"], encoding="utf-8").read(), "agent.py", "exec"), base)
P, number = base["P"], base["number"]
ONE, TWO, THREE = (number(2, at) for at in (1, 2, 3))
# More than one frame holds.
HUGE = 17 << 20


def compact(it):
    return len(json.dumps(it, ensure_ascii=False, separators=(",", ":")).encode())


class Daemon(base["Daemon"]):
    def __init__(self, name, program):
        super().__init__(name, program)
        self.space["CAPABILITIES"].append("long")

    def begin(self):
        found = super().begin()
        self.seq = max(self.seq, found["seq"])
        return found

    def even(self, it, key=""):
        if isinstance(it, str) and len(it) > 4096:
            return "%d of %s" % (len(it), hashlib.sha256(it.encode()).hexdigest())
        return super().even(it, key)

    def until(self, what, why, seconds=30):
        super().until(what, why if len(why) < 300 else why[:300] + "\u2026", seconds)

    def tell(self, call, **more):
        self.at += 1
        self.client.send({"id": 100000 + self.at, "call": call, **more})
        while (answer := self.client.next()).get("id") != 100000 + self.at:
            pass
        return answer

    def ask(self, thread, **more):
        found = self.tell("conversation", thread=thread, **more)["ok"]
        # Events come over a pipe of their own. After a new start only those that follow are heard.
        self.until(lambda: self.seq >= found["seq"], "everything before the conversation is there")
        return found

    def parts(self, thread, **more):
        found = [self.ask(thread, parts=True, **more)]
        while found[-1].get("earlier") is not None:
            found.append(self.ask(thread, parts=True, before=found[-1]["earlier"], **more))
        return found

    def joins(self, thread, least):
        """The parts become the whole, and none is much longer than it has to be."""
        for more in ({}, {"short": True}):
            whole, parts = self.ask(thread, **more), self.parts(thread, **more)
            if len(parts) < (1 if more else least):
                raise RuntimeError("%s: only %d parts" % (self.name, len(parts)))
            for at, part in enumerate(parts):
                sizes = [compact(it) for it in part["items"]]
                # The item that fills a part is still in it.
                if sum(sizes[1:]) > 540000 or at + 1 < len(parts) and sum(sizes) < 500000:
                    raise RuntimeError("%s: a part of %d bytes" % (self.name, sum(sizes)))
                if at and part["turns"]:
                    raise RuntimeError("%s: the turns are there twice" % self.name)
            items = [it for part in reversed(parts) for it in part["items"]]
            left_out = {id: size for part in parts for id, size in part.get("left_out", {}).items()}
            if items != whole["items"] or parts[0]["turns"] != whole["turns"] or left_out != whole.get("left_out", {}):
                raise RuntimeError("%s: the parts do not become the whole" % self.name)
            self.told.append(("in parts", [len(part["items"]) for part in parts]))
            self.keep("whole", whole)

    def keep(self, what, found):
        left_out = [[id, size] for id, size in found.get("left_out", {}).items()]
        # Where a part begins is a matter of the daemon.
        self.told.append((what, {**found, "seq": 0, "earlier": found.get("earlier") is not None, "left_out": left_out}))

    def part(self, thread, **more):
        found = self.ask(thread, parts=True, short=True, **more)
        self.keep("one part", found)
        return found.get("earlier")

    def whole_part(self, thread, **more):
        found = self.ask(thread, parts=True, **more)
        self.keep("one part", found)
        return found.get("earlier")


def story(d):
    d.begin()
    d.run(command="add_project", id=P, name="One", root=d.work)
    d.run(command="trust_project", project=P, trusted=True)
    for thread in (ONE, TWO, THREE):
        d.run(command="create_thread", id=thread, project=P, account="claude", workdir=d.work)

    # A short one comes at once, and an empty one too.
    d.part(ONE)
    d.send(ONE, "Hello")
    if d.part(ONE) is not None:
        raise RuntimeError("%s: a short conversation is in parts" % d.name)
    turns = []
    for _ in range(8):
        d.send(ONE, "much 200000")
        turns.append(d.turns[ONE]["id"])
    d.joins(ONE, 3)
    d.part(ONE, before=1)

    # What follows and what goes away between two parts.
    before = d.whole_part(ONE)
    d.send(ONE, "Hello again")
    before = d.whole_part(ONE, before=before)
    d.run(command="go_back", thread=ONE, turn=turns[5])
    d.whole_part(ONE, before=before)
    d.run(command="go_back", thread=ONE, turn=turns[0])
    d.whole_part(ONE, before=before)
    d.part(ONE)

    # Longer than a frame: a message, what is said to it, and the answer of a subagent.
    d.send(TWO, "x" * HUGE)
    d.send(TWO, "much %d" % HUGE)
    d.joins(TWO, 2)
    for it in d.ask(TWO)["items"]:
        d.told.append(("output", {**d.tell("output", thread=TWO, item=it["id"]), "id": 0}))
    d.run(command="fork", id=number(2, 9), thread=TWO)
    d.joins(number(2, 9), 2)
    # The next daemon finds it like that.
    d.end()
    d.begin()
    d.joins(TWO, 2)

    # Who cannot join them cannot get it, as before, and the others go on.
    d.space["CAPABILITIES"].remove("long")
    older = d.space["Client"]()
    older.send({"id": 1, "call": "conversation", "thread": TWO})
    try:
        said = older.next()
    except RuntimeError:
        said = None
    d.told.append(("too long", {"answer": said}))
    older.close()
    d.keep("still there", d.ask(THREE))
    d.end()


if __name__ == "__main__":
    base["Daemon"] = Daemon
    base["main"](story)
