"""Lets the daemon in Rust and the one in Blood work with the same stand-in for Codex, and compares what they tell.

    python codex.py <crucibled.exe in Rust> <crucibled.exe in Blood> <folder with stand_in.rs built as codex.exe> <folder of its own>

Windows only, takes about half a minute, and ends with 1 if something differs. Neither daemon can find the real Codex, so
nothing is ever sent to a model. The folder must be empty or not there.
"""
import json
import os
import sys
import threading
import time

HERE = os.path.dirname(os.path.abspath(__file__))
if __name__ == "__main__":
    source = open(os.path.join(HERE, "agent.py"), encoding="utf-8").read()
    space = {"__name__": "agent", "__file__": os.path.join(HERE, "agent.py")}
    exec(compile(source, "agent.py", "exec"), space)
    ROOT, P, number, thread = space["ROOT"], space["P"], space["number"], space["thread"]

PERSON = {"type": "chatgpt", "email": "Someone@example.com", "planType": "prolite"}


class Daemon(space["Daemon"]):
    def __init__(self, name, program):
        super().__init__(name, program)
        environment = {key: value for key, value in self.space["ENVIRONMENT"].items() if key.upper() != "CODEX_HOME" and not key.upper().startswith("OPENAI_")}
        environment.update(STAND_IN=os.path.join(HERE, "codex_server.py"))
        self.space["ENVIRONMENT"] = environment
        self.home = os.path.join(environment["HOME"], ".codex")
        self.made = []
        self.sign_in(self.home, PERSON)

    def sign_in(self, folder, account):
        os.makedirs(folder, exist_ok=True)
        with open(os.path.join(folder, "auth.json"), "w", encoding="utf-8") as file:
            json.dump(account, file)

    def folder(self, at):
        folder = os.path.join(self.work, "of %d" % at)
        os.makedirs(folder, exist_ok=True)
        return folder

    def begins(self, thread, text, state):
        self.words = ""
        self.run(command="send", thread=thread, text=text)
        said = {"hang": "Working.", "steer": "Waiting.", "late": "Waiting."}.get(text, "")
        self.until(lambda: self.state(thread) == state and (not said or self.words.endswith(said)) and time.perf_counter() > self.last + 0.05, "%r is %s" % (text, state))

    def ask(self, call, **more):
        self.at += 1
        self.client.send({"id": 100000 + self.at, "call": call, **more})
        while (answer := self.client.next()).get("id") != 100000 + self.at:
            pass
        answer.pop("id")
        return answer

    def accounts(self, call="check_accounts", **more):
        """Those of Codex, as they are after a call."""
        self.answer = answer = self.ask(call, **more)
        found = [it for it in answer.get("ok", {}).get("accounts", []) if it["provider"] == "codex"]
        found.sort(key=lambda it: it["name"])
        for it in found:
            if it["id"] != "codex" and it["id"] not in self.made:
                self.made.append(it["id"])
        # The daemon in Rust does not wait here until the program was asked.
        said = "ok" not in answer and answer or call != "add_account" and found
        self.told.append(("%s %s" % (call, json.dumps(more)), said))
        return found

    def even(self, it, key=""):
        it = super().even(it, key)
        if isinstance(it, str):
            for folder in (os.path.dirname(self.home), json.dumps(os.path.dirname(self.home))[1:-1]):
                it = it.replace(folder, "<home>")
            for name in self.made:
                it = it.replace(name, "<account %d>" % self.made.index(name))
        return it


def story(d):
    d.begin()
    d.accounts()
    d.run(command="add_project", id=P, name="One", root=d.work)
    d.run(command="trust_project", project=P, trusted=True)
    for at in range(1, 11):
        more = {2: {"model": "gpt-small", "effort": "high", "mode": "full"}, 3: {"mode": "read_only"}, 4: {"mode": "accept_edits"}, 5: {"mode": "automatic"}}.get(at, {})
        d.run(command="create_thread", id=thread(at), project=P, account="codex", workdir=d.folder(at), **more)
    one = thread(1)
    d.send(one, "Say  this first, please, and make sure that the title of it is cut at a word\nand more")
    d.send(one, "tools")
    d.send(one, "retry")
    d.look(one)

    def answers(text, *all):
        for answer in all:
            d.begins(one, text, "waiting")
            d.run(command="answer", thread=one, request=d.request(one), answer=answer)
            d.until(lambda: d.rests(one), "it goes on after %r" % answer)

    every = ({"answer": "allow"}, {"answer": "allow_session"}, {"answer": "deny", "reason": "Not now"}, {"answer": "deny"})
    for text in ("ask", "edit", "rights", "server"):
        answers(text, *every)
    answers("network", {"answer": "allow"})
    answers("question", {"answer": "choices", "choices": [["Red"], ["Because", "of it"]]}, {"answer": "deny"})
    answers("form", {"answer": "choices", "choices": [["Small"], ["3"], ["Yes"], ["a", "b"]]}, {"answer": "choices", "choices": [["Small"], ["many"], [], []]}, {"answer": "deny"})
    for text in ("page", "unknown", "withdraw"):
        d.send(one, text)
    for text in ("ask", "question", "form"):
        d.begins(one, text, "waiting")
        d.run(command="stop", thread=one)
        d.until(lambda: d.state(one) == "stopped" and d.rests(one), "it stopped")
    d.look(one)

    two = thread(2)
    d.run(command="set_extras", thread=two, extras={"speed": "fast"})
    d.begins(two, "hang", "running")
    d.run(command="send", thread=two, text="second", delivery="queue")
    d.until(lambda: len(d.threads[two].get("queue", [])) == 1, "one waits")
    d.run(command="stop", thread=two)
    d.until(lambda: d.state(two) == "stopped", "it stopped")
    d.send(two, "goes on")
    # With all rights a server need not ask for them.
    d.send(two, "server")
    d.look(two)

    three = thread(3)
    d.begins(three, "steer", "running")
    d.run(command="send", thread=three, text="and this", delivery="steer")
    d.until(lambda: d.rests(three), "it was steered")
    d.begins(three, "late", "running")
    d.run(command="send", thread=three, text="too late", delivery="steer")
    d.until(lambda: d.rests(three) and d.words.endswith("too late"), "it was said again")
    d.begins(three, "hang", "running")
    d.run(command="send", thread=three, text="heard", delivery="steer")
    d.until(lambda: d.words.endswith("Heard: heard"), "it was heard")
    d.run(command="stop", thread=three)
    d.until(lambda: d.state(three) == "stopped", "it stopped")
    d.look(three)

    four = thread(4)
    for text in ("crash", "vanish", "fail", "odd", "refuse", "/compact"):
        d.send(four, text)
    d.turn(four, command="compact")
    d.look(four)

    five = thread(5)
    d.send(five, "background")
    d.until(lambda: d.turns[five].get("on_its_own") and d.rests(five), "its own turn is over")
    d.send(five, "after it")
    d.look(five)

    # What a subagent does in the background goes on after the turn, and ends as it really did.
    ten = thread(10)
    d.send(ten, "helps")
    d.look(ten)
    d.send(ten, "helps on")
    d.until(lambda: not d.threads[ten].get("background"), "the subagent is done")
    d.look(ten)
    d.send(ten, "helps")
    d.run(command="stop_background", thread=ten, id=d.threads[ten]["background"][0]["id"])
    d.until(lambda: not d.threads[ten].get("background"), "the subagent was stopped")
    d.send(ten, "helps")
    d.send(ten, "crash")
    d.look(ten)

    six = thread(6)
    d.send(six, "Remember blue")
    d.send(six, "forget")
    d.run(command="restart", thread=six)
    d.send(six, "Which colour?")
    d.send(six, "forget\nand do not open")
    d.run(command="restart", thread=six)
    d.send(six, "Really?")
    d.send(six, "Again")
    d.look(six)

    # What it works toward.
    nine = thread(9)
    for text in ("/goal", "/goal clear", "/goal " + "x" * 4001):
        d.send(nine, text)
    d.send(nine, "/goal Make it green")
    for text in ("/goal", "/goal pause", "/goal clear", "/goal"):
        d.send(nine, text)
    d.look(nine)

    # The daemon ends while they work.
    seven, eight = thread(7), thread(8)
    d.begins(seven, "question", "waiting")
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
    d.turn(seven, command="answer", request=d.request(seven), answer={"answer": "choices", "choices": [["Blue"], []]})
    d.look(seven)
    d.begins(eight, "hang", "running")
    d.end(kills=True)
    back()
    d.until(lambda: d.rests(eight), "the cut turn went on")
    d.look(eight)
    logins(d)
    d.end()
    for at in range(1, 12):
        path = os.path.join(d.folder(at), "heard")
        if os.path.exists(path):
            with open(path, encoding="utf-8") as file:
                d.told.append(("what thread %d said to Codex" % at, [json.loads(line) for line in file]))


def logins(d):
    """Accounts of one's own, and one that shares all but the login."""
    for outcome in ("refuse", "refuse", "reset", "nothingToReset", "noCredit", "alreadyRedeemed", "odd", "reset"):
        path = os.path.join(d.home, "credit.txt")
        keys = open(path, encoding="utf-8").read().split()[1:] if os.path.exists(path) else []
        with open(path, "w", encoding="utf-8") as file:
            file.write(" ".join([outcome, *keys]))
        d.accounts("reset_limits", account="codex")
        d.told.append(("the answer", {key: it for key, it in d.answer.get("ok", d.answer).items() if key != "accounts"}))
        # Trying again uses up no other one.
        keys = open(path, encoding="utf-8").read().split()[1:]
        d.told.append(("keys", [keys.index(it) for it in keys]))
    for account in ("claude", "none"):
        d.accounts("reset_limits", account=account)
    d.accounts("add_account", provider="codex", name="Work")
    d.accounts()
    own = next(it["id"] for it in d.accounts() if it["name"] == "Work")
    d.sign_in(os.path.join(d.data, "accounts", own), {"type": "apiKey"})
    d.accounts()
    d.sign_in(os.path.join(d.data, "accounts", own), {"type": "chatgpt", "email": "other@example.com", "planType": "team"})
    d.accounts()
    d.run(command="create_thread", id=thread(10), project=P, account=own, workdir=d.folder(10))
    d.send(thread(10), "Who am I?")

    shadow = os.path.join(os.path.dirname(d.home), "second")
    d.sign_in(shadow, {"type": "chatgpt", "email": "third@example.com", "planType": "enterprise"})
    d.accounts("set_up_account", account=own, setup={"shadow": "~\\second", "arguments": "-c 'a=b c'"})
    d.accounts()
    d.told.append(("shared", {it: os.path.realpath(os.path.join(shadow, it)) for it in sorted(os.listdir(shadow))}))
    d.run(command="restart", thread=thread(10))
    d.send(thread(10), "And now?")
    os.rmdir(os.path.join(shadow, "sessions"))
    os.makedirs(os.path.join(shadow, "sessions", "mine"))
    d.accounts()
    d.run(command="create_thread", id=thread(11), project=P, account=own, workdir=d.folder(11))
    d.send(thread(11), "Does it work?")
    d.look(thread(11))
    d.accounts("set_up_account", account=own, setup={"shadow": "~\\.codex"})
    d.accounts()
    d.accounts("sign_out_account", account="codex")
    d.accounts()


def main():
    if os.path.exists(ROOT) and os.listdir(ROOT):
        sys.exit("%s is not empty" % ROOT)
    both = [Daemon("rust", space["RUST"]), Daemon("blood", space["BLOOD"])]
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
            for what, it in d.told + d.said:
                file.write("%s\n%s\n" % (d.even(what), json.dumps(d.even(it), ensure_ascii=False, indent=1)))
    print("\n".join(wrong) or "both told the whole story")
    one, other = (open(os.path.join(ROOT, d.name + ".txt"), encoding="utf-8").read() for d in both)
    print("%d and %d things were said, %s" % (len(both[0].told + both[0].said), len(both[1].told + both[1].said), "all the same" if one == other else "and they DIFFER"))
    sys.exit(bool(wrong) or one != other)


if __name__ == "__main__":
    main()
