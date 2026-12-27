"""Lets the daemon in Rust and the one in Blood work with the same stand-in for OpenCode, and compares what they tell.

    python opencode.py <crucibled.exe in Rust> <crucibled.exe in Blood> <folder with stand_in.rs built as opencode.exe> <folder of its own>

Windows only, takes about half a minute, and ends with 1 if something differs. Neither daemon can find the real
OpenCode, so nothing is ever sent to a model. Everything listens on 127.0.0.1 only. The folder must be empty or not
there.
"""
import http.server
import json
import os
import re
import sys
import threading

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from pair import P, ROOT, compare


class Ollama(http.server.BaseHTTPRequestHandler):
    """Has two models, and nothing else."""
    def do_GET(self):
        data = json.dumps({"models": [{"name": "qwen2.5-coder:7b"}, {"name": "llama3.2:latest", "size": 1}]}).encode()
        self.send_response(200 if self.path == "/api/tags" else 404)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def log_message(self, *_):
        pass


def paths(noted):
    return [it["told"]["path"] for it in noted if "told" in it]


def is_probe(noted):
    return not any(it.startswith("/api/session") for it in paths(noted))


def plain(noted):
    """Without what differs in how it is written."""
    told = noted.get("told")
    if not told:
        config = noted["variables"].get("OPENCODE_CONFIG_CONTENT")
        noted["variables"]["OPENCODE_CONFIG_CONTENT"] = config and json.loads(config)
        return noted
    if told["path"].endswith("/instructions/entries/crucible"):
        told["body"] = told["body"]["value"][:40]
    if told["path"].endswith("/environment"):
        # The daemon in Blood hides these from every agent.
        for name in ("CLAUDECODE", "CLAUDE_CODE_ENTRYPOINT"):
            told["body"]["variables"].pop(name, None)
    return noted


def story(d):
    def even(it, key=""):
        if isinstance(it, str):
            it = it.replace(d.served, "<crucible>").replace(os.path.join(ROOT, d.name), "<root>").replace(json.dumps(os.path.join(ROOT, d.name))[1:-1], "<root>")
            it = re.sub(r"msg_crucible_[0-9a-f]+", lambda found: d.names.setdefault(found[0], "message %d" % len(d.names)), it)
        return old(it, key)

    def noted():
        """What is asked when something changes comes at any time, so only what the user does keeps its place."""
        for all in every():
            parts, part = [], []
            for it in all:
                told = it.get("told")
                if not told or told["method"] == "POST" and told["path"] != "/api/session":
                    parts += sorted(part, key=json.dumps) + [it]
                    part = []
                elif told["path"] != "/api/model" or it not in part:
                    part.append(it)
            yield parts + sorted(part, key=json.dumps)

    old, d.even = d.even, even
    every, d.noted = d.noted, noted
    d.begin()
    d.run(command="add_project", id=P, name="One", root=d.work)
    d.run(command="trust_project", project=P, trusted=True)

    one = d.make("opencode", 1)
    d.send(one, "Say this first")
    d.send(one, "tools")
    d.answers(one, "ask", {"answer": "allow"}, {"answer": "deny", "reason": "Not now"}, {"answer": "deny"})
    d.answers(one, "ask oddly", {"answer": "allow"}, {"answer": "deny"})
    d.answers(one, "question", {"answer": "choices", "choices": [["Red"]]}, {"answer": "choices", "choices": [["My own"]]}, {"answer": "choices", "choices": [[]]}, {"answer": "deny"},
              {"answer": "deny", "reason": "Take any"})
    d.answers(one, "form", {"answer": "choices", "choices": [["X", "y"], ["No"], ["3"], ["1,5"], ["Done"]]}, {"answer": "choices", "choices": [[], ["Yes"], ["many"], [], []]})
    d.answers(one, "picky form", {"answer": "choices", "choices": [["wrong"]]})
    d.begins(one, "ask twice", "waiting")
    d.run(command="answer", thread=one, request=(first := d.request(one)), answer={"answer": "allow"})
    d.until(lambda: any(it != first and asked["thread"] == one for it, asked in d.requests.items()), "it asks again")
    d.run(command="answer", thread=one, request=d.request(one), answer={"answer": "allow"})
    d.until(lambda: d.rests(one), "both are answered")
    for text in ("odd form", "too late", "subagent", "retry", "fail", "fail oddly", "compacts itself", "refuse", "changes"):
        d.send(one, text)
    for text in ("/review the last commit", "/quiet", "/pdf a.pdf", "/tmp/a is odd", "/compact"):
        d.send(one, text)
    d.turn(one, command="compact")
    d.look(one)

    two = d.make("opencode", 2, model="p/a/b", effort="high", mode="accept_edits")
    d.begins(two, "hang", "running")
    d.run(command="stop", thread=two)
    d.until(lambda: d.rests(two), "it stopped")
    d.begins(two, "ask", "waiting")
    d.run(command="stop", thread=two)
    d.until(lambda: d.rests(two), "it stopped while it asked")
    d.begins(two, "never begins", "starting")
    d.run(command="stop", thread=two)
    d.until(lambda: d.rests(two), "its message was taken back")
    d.begins(two, "steer", "running")
    d.run(command="send", thread=two, text="and this", delivery="steer")
    d.until(lambda: d.rests(two), "it was steered")
    d.look(two)

    three = d.make("opencode", 3, mode="full")
    for text in ("background", "background agent"):
        d.turns[three] = {}
        d.send(three, text)
        d.until(lambda: d.turns[three].get("on_its_own") and d.rests(three), "its own turn is over")
    for text, task in (("serve on", "sh_2"), ("agent on", "ses_3_late")):
        d.send(three, text)
        d.run(command="stop_background", thread=three, id=task)
        d.until(lambda: not d.threads[three].get("background"), "nothing goes on")
    for text in ("crash", "vanish", "Again", "moves"):
        d.send(three, text)
    d.run(command="configure", thread=three, model="p/none", effort="low", mode="full")
    d.send(three, "With a model that is not there")
    d.run(command="configure", thread=three, model="nothing", effort="low", mode="full")
    d.send(three, "With an odd one")
    d.run(command="configure", thread=three, model="p/one", effort="low", mode="read_only")
    d.send(three, "With another one")
    d.send(three, "hang up")
    d.look(three)

    # What a subagent does in the background goes on after the turn, and ends as it really did.
    seven = d.make("opencode", 7)
    d.send(seven, "helps")
    d.look(seven)
    d.send(seven, "helps on")
    d.until(lambda: not d.threads[seven].get("background"), "the subagent is done")
    d.look(seven)
    d.send(seven, "helps")
    d.run(command="stop_background", thread=seven, id=d.threads[seven]["background"][0]["id"])
    d.until(lambda: not d.threads[seven].get("background"), "the subagent was stopped")
    d.send(seven, "helps")
    d.send(seven, "crash")
    d.look(seven)

    # The session is gone altogether.
    four = d.make("opencode", 4, mode="read_only")
    d.send(four, "Which colour?")
    d.run(command="restart", thread=four)
    os.remove(os.path.join(ROOT, d.name, "sessions", d.threads[four]["native"] + ".json"))
    d.send(four, "Still there?")
    d.send(four, "locks")
    d.run(command="restart", thread=four)
    d.send(four, "It has too many rights")
    d.look(four)

    # What its tool `execute` runs, as OpenCode really told it.
    six = d.make("opencode", 6)

    def runs(text, *answers):
        d.begins(six, text, "waiting")
        for answer in answers:
            d.until(lambda: any(it["thread"] == six for it in d.requests.values()), "%r asks" % text)
            d.run(command="answer", thread=six, request=(asked := d.request(six)), answer=answer)
            d.until(lambda: asked not in d.requests, "it was answered")
        d.until(lambda: d.rests(six), "%r is over" % text)
    yes = {"answer": "allow"}
    runs("script steps", yes, yes, yes)
    runs("script servers", yes, yes)
    runs("script subagents", yes, yes)
    runs("script refused", {"answer": "deny"})
    for text in ("script commands", "script failed", "script stopped", "script with much"):
        d.send(six, text)
    d.turns[six] = {}
    d.send(six, "script goes on")
    d.until(lambda: d.turns[six].get("on_its_own") and d.rests(six), "its result is there")
    d.send(six, "script on")
    d.run(command="stop_background", thread=six, id="cm_on")
    d.until(lambda: not d.threads[six].get("background"), "the script was stopped")
    d.look(six)

    # The daemon ends while they work.
    five = d.make("opencode", 5)
    d.send(five, "Remember blue")
    d.begins(five, "question", "waiting")
    d.end()
    d.back()
    d.turn(five, command="answer", request=d.request(five), answer={"answer": "choices", "choices": [["Blue"]]})
    d.begins(five, "hang", "running")
    d.end(kills=True)
    d.back()
    d.until(lambda: d.rests(five), "the cut turn went on")
    d.look(five)
    d.account("opencode")
    d.as_if("opencode", "broken", "old", "old and empty", "slow", "refusing", "refusing oddly", "dead")
    d.end()


if __name__ == "__main__":
    ollama = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Ollama)
    threading.Thread(target=ollama.serve_forever, daemon=True).start()
    compare("opencode_side.py", story, plain, is_probe, {"OLLAMA_HOST": "127.0.0.1:%d" % ollama.server_address[1]})
