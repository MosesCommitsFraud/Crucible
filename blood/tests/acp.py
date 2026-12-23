"""Lets the daemon in Rust and the one in Blood work with stand-ins for agents of the Agent Client Protocol, and compares
what they tell and what they say to them.

    python acp.py <crucibled.exe in Rust> <crucibled.exe in Blood> <folder with the stand-in> <folder of its own> [agent]

Windows only, takes a few minutes, and ends with 1 if something differs. Neither daemon can find a real agent, and none
gets to the network. The folder must be empty or not there.
"""
import json
import os
import re
import shutil
import sys
import threading
import time

HERE = os.path.dirname(os.path.abspath(__file__))
source = open(os.path.join(HERE, "agent.py"), encoding="utf-8").read()
space = {"__name__": "agent", "__file__": os.path.join(HERE, "agent.py")}
exec(compile(source, "agent.py", "exec"), space)
Daemon, ROOT, P, number = space["Daemon"], space["ROOT"], space["P"], space["number"]
PROGRAMS = {"antigravity": "agy", "fx": "fx", "grok": "grok", "kiro": "kiro-cli", "mine": "mine"}
ONLY = sys.argv[5:]
KINDS = {"antigravity": "agy", "fx": "fx", "grok": "grok", "kiro": "kiro", "mine": "mine"}

REGISTRY = {"agents": [
    {"id": "boat", "name": "Boat", "version": "1.2.0", "description": "Rows", "authors": ["Harbor"], "website": "https://example.com", "distribution": {
        "binary": {"windows-x86_64": {"archive": "https://example.com/a.zip", "cmd": "./boat.exe", "args": ["mine"], "env": {"MINE_KEY": "1"}}}}},
    {"id": "sail", "name": "A sail", "version": "2.0.0", "description": "Not a boat", "authors": [], "distribution": {"binary": {"windows-x86_64": {"archive": "https://example.com/b", "cmd": "sail.exe"}}}},
    {"id": "Bad Id", "name": "Bad", "version": "1", "distribution": {}}]}


class Speaker(Daemon):
    def __init__(self, name, program):
        super().__init__(name, program)
        self.home = os.path.join(ROOT, name, "home")
        stand = os.path.join(ROOT, name, "stand")
        os.makedirs(stand)
        for it in PROGRAMS.values():
            shutil.copy(os.path.join(space["STAND_IN"], "claude.exe"), os.path.join(stand, it + ".exe"))
        temp = os.path.join(ROOT, name, "temp")
        os.makedirs(temp)
        windows = os.environ["SYSTEMROOT"]
        environment = self.space["ENVIRONMENT"]
        for key in list(environment):
            if key.upper() in ("XAI_API_KEY", "FX_HOME", "MINE_KEY", "A"):
                del environment[key]
        # Nobody listens there, so nothing gets out.
        nowhere = "http://127.0.0.1:9"
        environment.update(PATH=";".join([stand, windows + "\\System32", windows]), STAND_IN=os.path.join(HERE, "acp_agent.py"), TEMP=temp, TMP=temp,
                           HTTPS_PROXY=nowhere, HTTP_PROXY=nowhere, ALL_PROXY=nowhere, NO_PROXY="")
        self.stand = stand
        os.makedirs(os.path.join(self.home, ".fx"))
        with open(os.path.join(self.home, ".fx", "settings.json"), "w") as file:
            json.dump({"providers": {"own": {}, "a:b": {}, "google": {}}}, file)

    def flag(self, name, there=True):
        path = os.path.join(self.home, name)
        if there:
            open(path, "w").close()
        elif os.path.exists(path):
            os.remove(path)

    def ask(self, call, **more):
        self.at += 1
        self.client.send({"id": 100000 + self.at, "call": call, **more})
        while (answer := self.client.next()).get("id") != 100000 + self.at:
            pass
        answer.pop("id")
        return answer

    def accounts(self, why, *ids):
        """What is known of these after all were looked at."""
        answer = self.ask("check_accounts")
        known = {it["id"]: it for it in answer["ok"]["accounts"]}
        for id in ids:
            self.told.append(("%s: the account %s" % (why, id), known.get(id)))

    def quiet(self, seconds=0.2):
        end = time.perf_counter() + 5
        while time.perf_counter() < self.last + seconds and time.perf_counter() < end:
            time.sleep(0.02)

    def begins(self, thread, text, state):
        self.words = ""
        self.run(command="send", thread=thread, text=text)
        said = {"hang": "Working.", "steer": "Waiting."}.get(text, "")
        self.until(lambda: self.state(thread) == state and self.words.endswith(said) and (state != "waiting" or any(it["thread"] == thread for it in self.requests.values())),
                   "%r is %s" % (text, state))
        self.quiet()

    def event(self, event):
        super().event(event)
        # The first piece comes with the entry itself.
        if event["event"] == "item" and event["data"].get("kind") == "text":
            self.words = event["data"]["text"]

    def even(self, it, key=""):
        it = super().even(it, key)
        if isinstance(it, str):
            for folder in (self.stand, self.home, os.path.dirname(self.data)):
                for form in (folder, json.dumps(folder)[1:-1]):
                    it = it.replace(form, "<place>")
        return it

    def heard(self, name):
        """What was said to those that worked, or to all that were only looked at."""
        lines = []
        for file in sorted(os.listdir(self.home)):
            if file == name or file.startswith(name + "-"):
                lines += [json.loads(it) for it in open(os.path.join(self.home, file), encoding="utf-8")]
        return lines


def plain(message):
    """Without Crucible's own tools, which only the daemon in Rust has."""
    params = message.get("params")
    if isinstance(params, dict):
        params.pop("mcpServers", None)
        prompt = params.get("_meta", {}).get("antigravity", {}).get("systemPrompt", {})
        if "append" in prompt:
            prompt["append"] = re.sub("Link every pull request.*?without that. ", "", prompt["append"])
    return message


def work(d, account, at, more):
    """Everything that a thread of this agent can go through."""
    one, two, three, four = (number(2, at * 16 + it) for it in range(4))

    def create(thread, **settings):
        folder = os.path.join(d.work, "%s-%d" % (account, int(thread[-1], 16) % 4))
        os.makedirs(folder, exist_ok=True)
        d.run(command="create_thread", id=thread, project=P, account=account, workdir=folder, **settings)

    def answers(thread, text, *all):
        for answer in all:
            d.begins(thread, text, "waiting")
            asked = d.request(thread)
            # It does not offer that.
            d.run(command="answer", thread=thread, request=asked, answer={"answer": "allow_session"})
            d.run(command="answer", thread=thread, request=asked, answer=answer)
            d.until(lambda: d.rests(thread), "it goes on after %r" % answer)

    create(one, mode="supervised")
    for text in ("Say this", "tools", "limit", "bad", "refuse", "full", "steps", "odd"):
        d.send(one, text)
    answers(one, "ask", {"answer": "allow"}, {"answer": "deny", "reason": "Not now"}, {"answer": "deny"})
    answers(one, "ask edit", {"answer": "allow"})
    answers(one, "ask further", {"answer": "choices", "choices": [["Always"]]}, {"answer": "deny"})
    answers(one, "form", {"answer": "choices", "choices": [["Me"], ["a"], ["Yes"]]}, {"answer": "deny"})
    if account == "grok":
        answers(one, "question", {"answer": "choices", "choices": [["mine"], ["C", "D"]]}, {"answer": "deny"})
        answers(one, "plan", {"answer": "allow"}, {"answer": "deny", "reason": "shorter"}, {"answer": "deny"})
    else:
        d.send(one, "question")
    d.begins(one, "ask", "waiting")
    d.run(command="stop", thread=one)
    d.until(lambda: d.rests(one), "it stopped")
    d.quiet()
    d.look(one)

    create(two, mode="full", **more)
    answers_none = lambda text: d.send(two, text)
    for text in ("Remember blue", "ask", "ask outside"):
        answers_none(text)
    d.begins(two, "hang", "running")
    d.run(command="send", thread=two, text="then this")
    d.run(command="stop", thread=two)
    d.until(lambda: d.state(two) == "stopped", "it stopped")
    d.quiet()
    if d.threads[two].get("queue"):
        d.send(two, "goes on")
    if account != "mine":
        d.begins(two, "steer", "running")
        d.run(command="send", thread=two, text="and this", delivery="steer")
        d.until(lambda: d.rests(two), "it was steered")
    d.send(two, "/compact")
    d.turn(two, command="compact")
    if account in ("grok", "antigravity"):
        d.send(two, "background")
        d.until(lambda: d.turns[two].get("on_its_own") and d.rests(two), "its own turn is over")
        d.quiet()
    # Continued in another process.
    d.send(two, "crash")
    d.send(two, "Which colour?")
    d.run(command="restart", thread=two)
    d.send(two, "Which colour now?")
    d.look(two)

    create(three, mode="accept_edits" if account in ("antigravity", "grok", "mine") else "automatic" if account == "fx" else "supervised")
    if account in ("antigravity", "grok", "mine"):
        d.send(three, "ask edit")
        answers(three, "ask outside", {"answer": "allow"})
    d.send(three, "vanish")
    d.send(three, "after it")
    d.send(three, "forget")
    d.run(command="restart", thread=three)
    d.send(three, "Which colour?")
    d.look(three)
    if account == "antigravity":
        create(four, mode="automatic", model="nothing like it")
        d.send(four, "Say so")


def story(d, account):
    d.begin()
    d.run(command="add_project", id=P, name="One", root=d.work)
    d.run(command="trust_project", project=P, trusted=True)
    own = account == "mine"
    if own:
        for wrong in ({"from": "local", "command": " ", "arguments": []}, {"from": "local", "command": "C:\\", "arguments": []}, {"from": "registry", "agent": "nobody"}):
            d.told.append((json.dumps(wrong), d.ask("add_account", provider="acp", acp=wrong)))
        added = d.ask("add_account", provider="acp", account="mine", name="My own", acp={"from": "local", "command": " mine", "arguments": ["mine"]})
        d.told.append(("whether it was added", "ok" in added))
    d.accounts("At first", account)

    more = {"antigravity": {"model": "pro", "effort": "high"}, "fx": {"model": "own:two", "effort": "low"}, "grok": {"model": "grok-4", "effort": "low"},
            "kiro": {"model": "claude-opus-5.5", "effort": "low"}, "mine": {"model": "b", "effort": "high"}}[account]
    work(d, account, list(KINDS).index(account) + 1, more)

    # What can be wrong with it.
    for flag in {"antigravity": ("old", "mute", "silent"), "fx": ("out", "mute"), "grok": ("out", "mute"), "kiro": ("out",), "mine": ("keyed", "locked", "keyed", "locked", "refuses")}[account]:
        if account == "mine" and flag == "refuses":
            break
        there = not os.path.exists(os.path.join(d.home, flag))
        d.flag(flag, there)
        if flag == "silent":
            break
        d.accounts("With %s %s" % (flag, there), account)
        if not own:
            d.flag(flag, False)
    if account == "mine":
        d.flag("locked")
        d.accounts("Locked", account)
        thread = number(2, 0x100)
        d.run(command="create_thread", id=thread, project=P, account=account, workdir=d.work, mode="supervised")
        d.send(thread, "Say it")
        d.flag("refuses")
        d.run(command="restart", thread=thread)
        d.send(thread, "Say more")
        d.flag("refuses", False)
        d.flag("stays")
        sign_out(d, account)
        d.flag("stays", False)
        sign_out(d, account)
        registry(d)
    elif account == "kiro":
        sign_out(d, account)
        d.flag("out", False)
    else:
        sign_out(d, account)
    d.flag("silent", False)
    # The daemon ends while it works.
    last = number(2, 0x101)
    d.run(command="create_thread", id=last, project=P, account=account, workdir=d.work, mode="supervised")
    d.accounts("Before the end", account)
    d.begins(last, "hang", "running")
    d.end()
    time.sleep(0.3)
    found = d.begin()
    d.until(lambda: d.rests(last), "the cut turn went on")
    d.look(last)
    d.end()


def sign_out(d, account):
    answer = d.ask("sign_out_account", account=account)
    if "ok" in answer:
        answer = {"ok": [it for it in answer["ok"]["accounts"] if it["id"] == account]}
        # Rust still looks at it again meanwhile.
        answer = "signed out"
    d.told.append(("signing out", answer))
    d.accounts("After signing out", account)


def registry(d):
    """Without a connection: from what was read before."""
    d.told.append(("no registry", d.ask("acp_agents", query="")))
    with open(os.path.join(d.data, "acp-registry.json"), "w") as file:
        json.dump(REGISTRY, file)
    for query in ("", "boat", "harbor", "sail", "nothing"):
        d.told.append(("agents for " + query, d.ask("acp_agents", query=query)))
    d.told.append(("nobody", d.ask("fetch_acp", agent="nobody")))
    place = os.path.join(d.data, "agents", "boat", "1.2.0", "windows-x86_64")
    os.makedirs(place)
    shutil.copy(os.path.join(d.stand, "mine.exe"), os.path.join(place, "boat.exe"))
    d.told.append(("the boat", d.ask("fetch_acp", agent="boat")))
    d.flag("locked", False)
    for name in ("boat", ""):
        added = d.ask("add_account", provider="acp", acp={"from": "registry", "agent": "boat", "method": "web"}, name="", account=name)
        d.told.append(("whether the boat was added", "ok" in added))
    added = d.ask("add_account", provider="acp", acp={"from": "registry", "agent": "sail"}, account="sail", setup={"program": os.path.join(d.stand, "mine.exe"), "arguments": "x"})
    d.told.append(("whether the sail was added", "ok" in added))
    d.accounts("From the registry", "boat", "sail")
    d.told.append(("agents that are here", d.ask("acp_agents", query="")))
    thread = number(2, 0x102)
    d.run(command="create_thread", id=thread, project=P, account="boat", workdir=d.work, mode="supervised")
    d.send(thread, "Say it")
    kept = json.load(open(os.path.join(d.data, "accounts.json"), encoding="utf-8"))
    d.told.append(("what is kept", [{**it, "id": "" if it["id"].startswith("acp-") else it["id"]} for it in kept]))


def main():
    if os.path.exists(ROOT) and os.listdir(ROOT):
        sys.exit("%s is not empty" % ROOT)
    bad = False
    top = ROOT
    for account in ONLY or KINDS:
        space["ROOT"] = globals()["ROOT"] = os.path.join(top, account)
        both = [Speaker("rust", space["RUST"]), Speaker("blood", space["BLOOD"])]
        wrong = []

        def tell(d):
            try:
                story(d, account)
            except Exception as error:
                wrong.append("%s: %s: %s" % (d.name, type(error).__name__, error))
                d.process.kill()

        runs = [threading.Thread(target=tell, args=(d,)) for d in both]
        for it in runs:
            it.start()
        for it in runs:
            it.join()
        texts = []
        for d in both:
            kind = KINDS[account]
            said = d.told + d.said + [("what the agent heard", plain(it)) for it in d.heard("heard-" + kind)]
            text = "".join("%s\n%s\n" % (d.even(what), json.dumps(d.even(it), ensure_ascii=False, indent=1)) for what, it in said)
            # How often it was asked about itself differs, but not what.
            asked = {json.dumps(d.even(plain(it)), sort_keys=True) for it in d.heard("asked-" + kind)}
            texts.append(text + "what it was asked about itself\n" + "\n".join(sorted(asked)) + "\n")
            with open(os.path.join(ROOT, d.name + ".txt"), "w", encoding="utf-8") as file:
                file.write(texts[-1])
        bad = bad or bool(wrong) or texts[0] != texts[1]
        print("%s: %s, %d and %d things were said, %s" % (account, "; ".join(wrong) or "both told the whole story", *(len(d.told + d.said) for d in both),
                                                         "all the same" if texts[0] == texts[1] else "and they DIFFER"))
    sys.exit(bad)


if __name__ == "__main__":
    main()
