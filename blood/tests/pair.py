"""What the comparisons of the daemon in Rust and the one in Blood for one agent share. Not started by itself.

Each of them is started like `agent.py`, and its stand-in notes what it was started with and what it was told. All of
that is compared too.
"""
import json
import os
import subprocess
import sys
import threading
import time
import types

HERE = os.path.dirname(os.path.abspath(__file__))


def load():
    space = {"__name__": "agent", "__file__": os.path.join(HERE, "agent.py")}
    with open(space["__file__"], encoding="utf-8") as file:
        exec(compile(file.read(), "agent.py", "exec"), space)
    return space


SPACE = load()
number, P, ROOT = SPACE["number"], SPACE["P"], SPACE["ROOT"]


def thread(at):
    return number(2, at)


class Daemon(SPACE["Daemon"]):
    def __init__(self, name, program, stand_in, variables):
        super().__init__(name, program)
        self.notes = os.path.join(ROOT, name, "notes")
        os.makedirs(self.notes)
        self.space["ENVIRONMENT"].update(STAND_IN=os.path.join(HERE, stand_in), STAND_IN_NOTES=self.notes, **variables)

        self.process = None
        self.space["subprocess"] = types.SimpleNamespace(DEVNULL=subprocess.DEVNULL, Popen=self.launch)

    def launch(self, *arguments, **more):
        """Known at once, so that one that never listens is stopped too."""
        self.process = subprocess.Popen(*arguments, **more)
        return self.process

    def make(self, account, at, **more):
        self.run(command="create_thread", id=thread(at), project=P, account=account, workdir=self.work, **more)
        return thread(at)

    def event(self, event):
        super().event(event)
        if event["event"] == "item":
            self.words += event["data"].get("text") or ""

    def begins(self, thread, text, state):
        """What it says first is told by then."""
        self.words = ""
        self.run(command="send", thread=thread, text=text)
        said = {"hang": "Working.", "steer": "Waiting.", "late": "Waiting."}.get(text, "")
        self.until(lambda: self.state(thread) == state and self.words.endswith(said) and time.perf_counter() > self.last + 0.05, "%r is %s" % (text, state))

    def answers(self, thread, text, *all):
        """Asked by the agent over `text`, and answered in all these ways, each in a turn of its own."""
        for answer in all:
            self.begins(thread, text, "waiting")
            self.run(command="answer", thread=thread, request=self.request(thread), answer=answer)
            self.until(lambda: self.rests(thread), "it goes on after %r" % answer)

    def back(self):
        found = self.begin()
        found["seq"] = 0
        found["overview"].pop("defaults", None)
        self.told.append(("after a restart", found))

    def call(self, call, **more):
        self.at += 1
        self.client.send({"id": 100000 + self.at, "call": call, **more})
        while (answer := self.client.next()).get("id") != 100000 + self.at:
            pass
        return answer

    def as_if(self, id, *all):
        """What is found out about the account when its program is told to behave like this."""
        for what in all:
            setup = {"variables": [{"name": "STAND_IN_IS", "value": what}]}
            assert "ok" in self.call("set_up_account", account=id, setup=setup)
            self.account(id)

    def account(self, id):
        known = next(it for it in self.client.ask("check_accounts")["ok"]["accounts"] if it["id"] == id)
        self.told.append(("the account", known))

    def noted(self):
        """What each stand-in noted, in the order in which they were started."""
        all = []
        for name in sorted(os.listdir(self.notes)):
            with open(os.path.join(self.notes, name), encoding="utf-8") as file:
                all.append([json.loads(line) for line in file])
        return all


def compare(stand_in, story, plain, is_probe, variables=None):
    """`plain` takes away what only one of them can have, or all of it, and `is_probe` knows a program that was only asked what it is."""
    if os.path.exists(ROOT) and os.listdir(ROOT):
        sys.exit("%s is not empty" % ROOT)
    both = [Daemon(name, SPACE[name.upper()], stand_in, variables or {}) for name in ("rust", "blood")]
    wrong = []

    def tell(d):
        try:
            story(d)
        except Exception as error:
            wrong.append("%s: %s: %s" % (d.name, type(error).__name__, error))
            if d.process:
                d.process.kill()

    runs = [threading.Thread(target=tell, args=(d,)) for d in both]
    for it in runs:
        it.start()
    for it in runs:
        it.join()
    texts = []
    for d in both:
        noted = [[it for it in map(plain, all) if it] for all in d.noted()]
        # How often it is asked what it is does not matter, only how.
        probes = {json.dumps(d.even(it), sort_keys=True) for it in noted if is_probe(it)}
        # When an answer comes between the events differs from run to run.
        all = d.told + d.said + [("it was told", it) for it in noted if not is_probe(it)] + [("asked what it is", json.loads(it)) for it in sorted(probes)]
        text = "".join("%s\n%s\n" % (d.even(what), json.dumps(d.even(it), ensure_ascii=False, indent=1, sort_keys=True)) for what, it in all)
        with open(os.path.join(ROOT, d.name + ".txt"), "w", encoding="utf-8") as file:
            file.write(text)
        texts.append((len(all), text))
    print("\n".join(wrong) or "both told the whole story")
    print("%d and %d things were said, %s" % (texts[0][0], texts[1][0], "all the same" if texts[0][1] == texts[1][1] else "and they DIFFER"))
    sys.exit(bool(wrong) or texts[0][1] != texts[1][1])
