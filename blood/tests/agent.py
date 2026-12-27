"""Lets the daemon in Rust and the one in Blood work with the same stand-in for Claude Code, and compares what they tell.

    python agent.py <crucibled.exe in Rust> <crucibled.exe in Blood> <folder with stand_in.rs built as claude.exe> <folder of its own>

Windows only, takes about half a minute, and ends with 1 if something differs. Neither daemon can find the real Claude
Code, so nothing is ever sent to a model. The folder must be empty or not there.
"""
import json
import os
import re
import shutil
import sys
import threading
import time

HERE = os.path.dirname(os.path.abspath(__file__))
RUST, BLOOD, STAND_IN, ROOT = map(os.path.abspath, sys.argv[1:5])
TIMES = {"created", "updated", "started", "ended", "since", "kept", "limits_at", "settled", "revived"}
# What one of them always writes and the other one leaves out. A reader fills in the same.
USUAL = ({}, [], None, False, 0, "")
ID = re.compile("[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}")
# What lets an agent use the tools of Crucible: two ids in Rust, pure chance in Blood.
TOKEN = re.compile("(?:%s){2}|[0-9a-f]{64}" % ID.pattern)


def number(kind, at):
    return "01900000-0000-7000-8000-%04x%08x" % (kind, at)


P = number(1, 1)


class Daemon:
    def __init__(self, name, program):
        self.name, self.program = name, program
        self.data = os.path.join(ROOT, name, "data")
        self.work = os.path.join(ROOT, name, "work")
        home = os.path.join(ROOT, name, "home")
        for folder in (self.data, self.work, home):
            os.makedirs(folder)
        # Agents only get the daemon's own tools if the program that serves them lies beside it.
        served = os.path.join(os.path.dirname(program), "crucible.exe")
        if not os.path.exists(served):
            beside = os.path.join(ROOT, name, "bin")
            os.makedirs(beside)
            shutil.copy(os.path.join(os.path.dirname(RUST), "crucible.exe"), beside)
            self.program = program = shutil.copy(program, os.path.join(beside, "crucibled.exe"))
            served = os.path.join(beside, "crucible.exe")
        self.served = served
        source = open(os.path.join(HERE, "boundary.py"), encoding="utf-8").read()
        self.space = {"__name__": "boundary"}
        argv, sys.argv = sys.argv, ["boundary.py", program, self.data]
        exec(compile(source, "boundary.py", "exec"), self.space)
        sys.argv = argv
        # Nothing but the stand-in can be found.
        windows = os.environ["SYSTEMROOT"]
        hidden = {"CLAUDE_CONFIG_DIR", "ANTHROPIC_BASE_URL", "ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN"}
        environment = {key: value for key, value in self.space["ENVIRONMENT"].items() if key.upper() not in hidden | {"PATH"}}
        environment.update(PATH=";".join([STAND_IN, windows + "\\System32", windows]), USERPROFILE=home, HOME=home, APPDATA=home, LOCALAPPDATA=home,
                           STAND_IN=os.path.join(HERE, "claude.py"), STAND_IN_PYTHON=sys.executable, STAND_IN_NOTES="1")
        self.space["ENVIRONMENT"] = environment
        self.told, self.said, self.names, self.at, self.last, self.words = [], [], {}, 0, 0, ""

    def folder(self, at):
        """The last ones work at the same time, and the daemon in Rust notes who shares a folder."""
        folder = os.path.join(self.work, "own") if at == 8 else self.work
        os.makedirs(folder, exist_ok=True)
        return folder

    def begin(self):
        self.leaving = False
        self.process, self.client, _ = self.space["start"]()
        self.seq = 0
        self.watcher = self.space["Client"]()
        found = self.watcher.ask("subscribe")["ok"]
        self.turns = {it["thread"]: it for it in found["overview"]["turns"]}
        self.threads = {it["id"]: it for it in found["overview"]["threads"]}
        self.requests = {it["id"]: it for it in found["overview"]["requests"]}
        self.changed = threading.Condition()
        threading.Thread(target=self.listen, args=(self.watcher,), daemon=True).start()
        return found

    def listen(self, watcher):
        try:
            while message := watcher.next():
                if message["message"] == "event" and not self.leaving:
                    with self.changed:
                        self.event(message["event"])
                        self.seq = message["seq"]
                        self.changed.notify_all()
        except (OSError, ValueError):
            pass

    def event(self, event):
        self.last = time.perf_counter()
        kind, it = event["event"], event["data"]
        # When Git has said which branch a turn runs on differs from run to run.
        if kind == "thread" and (known := self.threads.get(it["id"])) and {**known, "ran_on": 0} == {**it, "ran_on": 0} and known != it:
            self.threads[it["id"]] = it
            return
        if kind == "turn":
            self.turns[it["thread"]] = it
        elif kind == "thread":
            self.threads[it["id"]] = it
        elif kind == "request_opened":
            self.requests[it["id"]] = it
        elif kind == "request_closed":
            self.requests.pop(it["request"], None)
        elif kind == "append":
            self.words += it["text"]
        last = self.told[-1][1] if self.told else None
        # How streamed text is cut depends on the time.
        if kind == "append" and last and last.get("event") == "append" and last["data"]["item"] == it["item"]:
            last["data"]["text"] += it["text"]
            return
        self.told.append(("event", event))

    def until(self, what, why, seconds=8):
        end = time.perf_counter() + seconds
        with self.changed:
            while not what():
                if time.perf_counter() > end:
                    raise RuntimeError("%s: waited in vain until %s" % (self.name, why))
                self.changed.wait(0.02)

    def run(self, **body):
        self.at += 1
        self.client.send({"id": 100000 + self.at, "call": "run", "command": number(9, self.at), "body": body})
        while (answer := self.client.next()).get("id") != 100000 + self.at:
            pass
        self.said.append(("answer to " + json.dumps(body), {key: {**answer[key], "seq": 0} for key in ("ok", "err") if key in answer}))
        return "ok" in answer

    def state(self, thread):
        return self.turns[thread]["state"] if thread in self.turns else None

    def rests(self, thread):
        # One turn may end and the next one begin with the message after that.
        return time.perf_counter() > self.last + 0.05 and self.state(thread) not in (None, "starting", "running", "waiting", "stopping") and not self.threads[thread].get("queue")

    def turn(self, thread, **body):
        """Something that begins a turn, and then until it is over."""
        before = self.turns.get(thread, {}).get("id")
        self.run(thread=thread, **body)
        self.until(lambda: self.turns.get(thread, {}).get("id") != before and self.rests(thread), "%r is done" % body)

    def send(self, thread, text, **more):
        self.turn(thread, command="send", text=text, **more)

    def begins(self, thread, text, state):
        # Another one before may have ended with the same words, and would count as this one.
        self.words = ""
        self.run(command="send", thread=thread, text=text)
        said = {"hang": "Working.", "steer": "Waiting."}.get(text, "")
        self.until(lambda: self.state(thread) == state and self.told[-1][1]["event"] == "turn" and (not said or self.words.endswith(said)),
                   "%r is %s" % (text, state))

    def request(self, thread):
        return next(it["id"] for it in self.requests.values() if it["thread"] == thread)

    def look(self, thread):
        self.at += 1
        self.client.send({"id": 100000 + self.at, "call": "conversation", "thread": thread})
        while (answer := self.client.next()).get("id") != 100000 + self.at:
            pass
        # Events come over a pipe of their own.
        self.until(lambda: self.seq >= answer["ok"]["seq"], "everything before the conversation is there")
        self.told.append(("conversation", {**answer["ok"], "seq": 0}))

    def look_short(self, thread):
        """The conversation without what makes it long, and then the rest of it, which makes it whole again."""
        def ask(call, **more):
            self.at += 1
            self.client.send({"id": 100000 + self.at, "call": call, "thread": thread, **more})
            while (answer := self.client.next()).get("id") != 100000 + self.at:
                pass
            return answer

        whole, short = ask("conversation")["ok"], ask("conversation", short=True)["ok"]
        left_out = short.pop("left_out")
        self.told.append(("short", {**short, "seq": 0, "left_out": [[id, size] for id, size in left_out.items()]}))
        for it in short["items"]:
            if it["id"] in left_out:
                it["output"] = ask("output", item=it["id"])["ok"]["output"]
                if len(it["output"].encode()) != left_out[it["id"]]:
                    raise RuntimeError("%s: another length was said" % self.name)
        if short != whole:
            raise RuntimeError("%s: the short conversation does not become whole" % self.name)
        for item in (whole["items"][0]["id"], P):
            self.told.append(("no output", {**ask("output", item=item), "id": 0}))

    def end(self, kills=False):
        if kills:
            self.process.kill()
        else:
            # Which of its last events still arrive depends on the time. What came of them is seen after the next start.
            self.leaving = True
            self.client.ask("shutdown")
        self.process.wait(20)

    def even(self, it, key=""):
        """Without what has to differ: when it was, ids, and folders."""
        if isinstance(it, dict):
            if it.get("title") == "Crucible" and "version" in it:
                # Each daemon has a version of its own.
                it = {**it, "version": "its own"}
            return {name: self.even(value, name) for name, value in sorted(it.items()) if name != "ran_on" and value not in USUAL or isinstance(value, bool) and value}
        if isinstance(it, list):
            return [self.even(value) for value in it]
        if key in TIMES and it or key == "folder" and it or key == "resets" and it != 2000000000000:
            return "a time"
        if isinstance(it, str):
            for folder in (self.work, self.data):
                it = it.replace(folder, "<folder>").replace(json.dumps(folder)[1:-1], "<folder>")
            it = it.replace(self.served, "<crucible>").replace(json.dumps(self.served)[1:-1], "<crucible>")
            # Rust says besides why a file cannot be read.
            it = re.sub(r"(the image .* is gone): .*", r"\1", re.sub(r"session-\d+", "session", it))
            it = TOKEN.sub("<token>", it)
            return ID.sub(lambda found: self.names.setdefault(found[0], "#%d" % len(self.names)), it)
        return it


def plain(arguments):
    at = arguments.index("--settings") + 1
    arguments[at] = json.loads(arguments[at])
    if "--mcp-config" in arguments:
        at = arguments.index("--mcp-config") + 1
        arguments[at] = json.loads(arguments[at])
    return arguments


def thread(at):
    return number(2, at)


def story(d):
    d.begin()
    d.run(command="add_project", id=P, name="One", root=d.work)
    d.run(command="trust_project", project=P, trusted=True)
    for at in range(1, 10):
        more = {"model": "claude-opus-4-6", "effort": "high", "mode": "full"} if at == 2 else {}
        d.run(command="create_thread", id=thread(at), project=P, account="claude", workdir=d.folder(at), **more)
    one = thread(1)
    d.run(command="send", thread=one, text="  ")
    d.send(one, "Say  this first, please, and make sure that the title of it is cut at a word\nand more")
    d.send(one, "tools")
    d.send(one, "retry")
    d.send(one, "at length")
    d.look(one)
    d.look_short(one)

    def answers(text, *all):
        for answer in all:
            d.begins(one, text, "waiting")
            d.run(command="answer", thread=one, request=d.request(one), answer=answer)
            d.until(lambda: d.rests(one), "it goes on after %r" % answer)

    answers("ask", {"answer": "allow"}, {"answer": "allow_session"}, {"answer": "deny", "reason": "Not now"}, {"answer": "deny"})
    d.begins(one, "question", "waiting")
    asked = d.request(one)
    for answer in ({"answer": "allow"}, {"answer": "choices", "choices": [["Red"]]}, {"answer": "choices", "choices": [["Red"], ["A", "B"]]}):
        d.run(command="answer", thread=one, request=asked, answer=answer)
    d.until(lambda: d.rests(one), "the question is answered")
    d.run(command="answer", thread=one, request=asked, answer={"answer": "deny"})
    answers("plan", {"answer": "allow"}, {"answer": "deny", "reason": "Shorter"})
    d.send(one, "withdraw")

    two = thread(2)
    d.run(command="set_extras", thread=two, extras={"window": "1m", "thinking": "off", "speed": "fast"})
    d.run(command="stop", thread=two)
    d.begins(two, "hang", "running")
    d.run(command="send", thread=two, text="second")
    d.run(command="send", thread=two, text="third", delivery="queue")
    d.run(command="send", thread=two, text="fourth", delivery="fresh")
    waits = [it["turn"] for it in d.threads[two]["queue"]] if len(d.threads[two].get("queue", [])) == 3 else None
    d.until(lambda: len(d.threads[two].get("queue", [])) == 3, "three wait")
    waits = waits or [it["turn"] for it in d.threads[two]["queue"]]
    d.run(command="move_queued", thread=two, turn=waits[2], before=waits[0])
    d.run(command="move_queued", thread=two, turn=waits[2], before=None)
    d.run(command="move_queued", thread=two, turn=waits[0], before=waits[2])
    d.run(command="change_queued", thread=two, turn=waits[1], text="third, changed")
    d.run(command="change_queued", thread=two, turn=waits[1], text=" ")
    d.run(command="change_queued", thread=two, turn=P, text="x")
    d.run(command="unqueue", thread=two, turn=waits[0])
    d.run(command="set_state", thread=two, state="archived")
    d.run(command="delete_thread", thread=two)
    d.run(command="trust_project", project=P, trusted=False)
    d.run(command="restart", thread=two)
    d.run(command="compact", thread=two)
    d.run(command="stop", thread=two)
    d.until(lambda: d.state(two) == "stopped", "it stopped")
    d.send(two, "goes on")
    d.look(two)

    three = thread(3)
    d.begins(three, "steer", "running")
    d.run(command="send", thread=three, text="and this", delivery="steer")
    d.until(lambda: d.rests(three), "it was steered")
    d.begins(three, "hang", "running")
    d.run(command="send", thread=three, text="never read", delivery="steer")
    d.run(command="send", thread=three, text="nor this", delivery="steer")
    d.run(command="stop", thread=three)
    d.until(lambda: d.state(three) == "stopped", "it stopped")
    d.send(three, "again")
    d.look(three)

    four = thread(4)
    for text in ("crash", "vanish", "fail", "odd", "/compact"):
        d.send(four, text)
    d.turn(four, command="compact")
    d.turn(four, command="compact", idle=True)
    d.look(four)

    five = thread(5)
    d.send(five, "background")
    d.until(lambda: not d.threads[five].get("background") and d.turns[five].get("on_its_own") and d.rests(five), "its own turn is over")
    d.send(five, "serve")
    d.run(command="stop_background", thread=five, id="t1")
    d.run(command="stop_background", thread=five, id="t9")
    d.send(five, "asks later")
    d.until(lambda: any(it["thread"] == five for it in d.requests.values()), "what works in the background asks")
    d.run(command="answer", thread=five, request=d.request(five), answer={"answer": "allow"})
    d.until(lambda: d.turns[five].get("on_its_own") and d.rests(five), "it was told the answer")
    d.send(five, "crash")
    d.send(five, "after it")
    d.send(five, "halted")
    d.until(lambda: d.state(five) == "failed", "the limit has stopped it")
    halted = d.turns[five]
    time.sleep(max(halted["usage"]["limits"][0]["resets"] / 1000 - time.time() + 0.2, 0))
    d.turn(five, command="resume", turn=halted["id"], resumes=True)
    d.look(five)

    # What a subagent does in the background goes on after the turn, and ends as it really did.
    nine = thread(9)
    d.send(nine, "helps")
    d.look(nine)
    d.send(nine, "helps on")
    d.until(lambda: not d.threads[nine].get("background"), "the subagent is done")
    d.look(nine)
    d.send(nine, "helps")
    d.send(nine, "crash")
    d.look(nine)
    d.send(nine, "helps")

    six = thread(6)
    d.send(six, "Remember blue")
    d.send(six, "forget")
    d.run(command="restart", thread=six)
    d.send(six, "Which colour?")
    d.send(six, "Really?")
    d.look(six)
    d.send(six, "Anew", delivery="fresh")

    # The daemon ends while they work.
    seven, eight = thread(7), thread(8)
    d.begins(seven, "question", "waiting")
    d.run(command="send", thread=seven, text="waits")
    d.begins(eight, "hang", "running")
    d.end()
    time.sleep(0.3)

    def back():
        found = d.begin()
        found["seq"] = 0
        found["overview"].pop("defaults", None)
        d.told.append(("after a restart", found))

    back()
    d.until(lambda: d.rests(eight), "the cut turn went on")
    d.run(command="answer", thread=seven, request=d.request(seven), answer={"answer": "allow"})
    d.turn(seven, command="answer", request=d.request(seven), answer={"answer": "choices", "choices": [["Blue"], []]})
    d.look(seven)
    d.begins(eight, "ask", "waiting")
    # As if the power went out for the program, but not for the computer.
    d.end(kills=True)
    back()
    d.run(command="answer", thread=eight, request=P, answer={"answer": "deny"})
    d.send(eight, "still there?")
    d.begins(eight, "hang", "running")
    d.end(kills=True)
    back()
    d.until(lambda: d.rests(eight), "the cut turn went on")
    d.look(eight)
    # Nothing goes on any more since the daemon has ended.
    d.look(nine)
    d.run(command="set_state", thread=eight, state="archived")
    d.run(command="delete_thread", thread=eight)
    known = next(it for it in d.client.ask("check_accounts")["ok"]["accounts"] if it["id"] == "claude")
    d.told.append(("the account", {key: known.get(key) for key in ("name", "version", "problem", "email", "plan", "models", "limits")}))
    d.end()
    for at in (1, 8):
        with open(os.path.join(d.folder(at), "arguments")) as file:
            for line in file:
                d.told.append(("arguments", plain(json.loads(line))))


def main(story=story):
    if os.path.exists(ROOT) and os.listdir(ROOT):
        sys.exit("%s is not empty" % ROOT)
    both = [Daemon("rust", RUST), Daemon("blood", BLOOD)]
    wrong = []

    def tell(d):
        try:
            story(d)
        except Exception as error:
            wrong.append("%s: %s: %s" % (d.name, type(error).__name__, error))
            d.process.kill()

    runs = [threading.Thread(target=tell, args=(d,)) for d in both]
    for it in runs:
        it.start()
    for it in runs:
        it.join()
    for d in both:
        with open(os.path.join(ROOT, d.name + ".txt"), "w", encoding="utf-8") as file:
            # When an answer comes between the events differs from run to run.
            for what, it in d.told + d.said:
                file.write("%s\n%s\n" % (d.even(what), json.dumps(d.even(it), ensure_ascii=False, indent=1)))
    print("\n".join(wrong) or "both told the whole story")
    one, other = (open(os.path.join(ROOT, d.name + ".txt"), encoding="utf-8").read() for d in both)
    print("%d and %d things were said, %s" % (len(both[0].told + both[0].said), len(both[1].told + both[1].said), "all the same" if one == other else "and they DIFFER"))
    sys.exit(bool(wrong) or one != other)


if __name__ == "__main__":
    main()
