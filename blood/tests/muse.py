"""Lets the daemon in Rust and the one in Blood work with the same stand-in for Muse Code, and compares what they tell.

    python muse.py <crucibled.exe in Rust> <crucibled.exe in Blood> <folder with stand_in.rs built as muse.exe> <folder of its own>

Windows only, takes about ten seconds, and ends with 1 if something differs. Neither daemon can find the real Muse Code,
so nothing is ever sent to a model. The folder must be empty or not there.
"""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from pair import P, compare

SPARK = "muse-spark-1.3"


def is_probe(noted):
    arguments = noted[0]["arguments"]
    return "--version" in arguments or "--no-session-log" in arguments


def plain(noted):
    """Without Crucible's own tools, which only the daemon in Rust has."""
    told = noted.get("told")
    if not told:
        return noted
    params = told.get("params", {})
    if told.get("method") == "initialize":
        params["capabilities"] = {}
        params["clientInfo"]["version"] = ""
    servers = params.get("config", {}).get("mcpServers", {})
    servers.pop("crucible", None)
    if not servers:
        params.pop("config", None)
    # The daemon in Rust writes the folder in the way of Windows' own here.
    if "workspaceRoots" in params:
        params["workspaceRoots"] = [it.replace("\\\\?\\", "") for it in params["workspaceRoots"]]
    return noted


def story(d):
    d.begin()
    d.run(command="add_project", id=P, name="One", root=d.work)
    d.run(command="trust_project", project=P, trusted=True)

    one = d.make("muse", 1)
    d.send(one, "Say this first")
    d.send(one, "tools")
    d.send(one, "/tidy the attic")
    d.answers(one, "ask", {"answer": "allow"}, {"answer": "deny", "reason": "Not now"}, {"answer": "deny"})
    d.answers(one, "ask file", {"answer": "allow"})
    d.answers(one, "ask odd", {"answer": "allow"})
    d.begins(one, "parts", "waiting")
    first = d.request(one)
    # Muse offers nothing that lasts.
    d.run(command="answer", thread=one, request=first, answer={"answer": "allow_session"})
    d.run(command="answer", thread=one, request=first, answer={"answer": "allow"})
    d.until(lambda: d.state(one) == "waiting" and any(it["id"] != first for it in d.requests.values()), "the second part is asked")
    d.run(command="answer", thread=one, request=d.request(one), answer={"answer": "deny", "reason": "Only that"})
    d.until(lambda: d.rests(one), "the parts are answered")
    d.answers(one, "question", {"answer": "choices", "choices": [["Red"], ["Red", "Blue", "and mine"]]}, {"answer": "choices", "choices": [["My own"], []]}, {"answer": "deny"})
    d.send(one, "withdraw")
    d.look(one)

    two = d.make("muse", 2, model="muse-other", effort="high", mode="full")
    d.begins(two, "hang", "running")
    d.run(command="send", thread=two, text="never read", delivery="steer")
    d.run(command="stop", thread=two)
    d.until(lambda: d.rests(two), "it stopped")
    d.begins(two, "steer", "running")
    d.run(command="send", thread=two, text="and this", delivery="steer")
    d.until(lambda: d.rests(two), "it was steered")
    d.send(two, "play helper")
    d.send(two, "play workflow")
    d.until(lambda: not d.threads[two].get("background") and d.turns[two].get("on_its_own") and d.rests(two), "its own turn is over")
    d.look(two)

    three = d.make("muse", 3, mode="automatic")
    d.turn(three, command="compact")
    for text in ("fail", "odd end", "failed", "refuse", "gap", "unseen", "crash", "vanish", "Again"):
        d.send(three, text)
    d.turn(three, command="compact")
    d.look(three)

    four = d.make("muse", 4)
    d.send(four, "background")
    d.until(lambda: not d.threads[four].get("background") and d.turns[four].get("on_its_own") and d.rests(four), "its own turn is over")
    d.send(four, "serve")
    d.run(command="stop_background", thread=four, id="served")
    d.until(lambda: not d.threads[four].get("background"), "it is not served any more")
    d.send(four, "helper asks")
    d.until(lambda: d.state(four) == "waiting", "the helper asks")
    d.run(command="answer", thread=four, request=d.request(four), answer={"answer": "allow"})
    d.until(lambda: d.rests(four), "the helper goes on")
    d.look(four)

    five = d.make("muse", 5, mode="read_only")
    d.send(five, "Only look")
    d.send(five, "ask")
    d.run(command="configure", thread=five, model=SPARK, effort="low", mode="supervised")
    d.send(five, "With other settings")
    d.send(five, "forget")
    d.run(command="restart", thread=five)
    d.send(five, "Which colour?")
    d.look(five)

    # The daemon ends while they work.
    six = d.make("muse", 6)
    d.send(six, "Remember blue")
    d.begins(six, "question", "waiting")
    d.end()
    d.back()
    d.turn(six, command="answer", request=d.request(six), answer={"answer": "choices", "choices": [["Blue"], []]})
    d.begins(six, "hang", "running")
    d.end(kills=True)
    d.back()
    d.until(lambda: d.rests(six), "the cut turn went on")
    d.look(six)
    d.account("muse")
    d.as_if("muse", "broken", "older", "unwilling", "signed out")
    d.end()


if __name__ == "__main__":
    compare("muse_side.py", story, plain, is_probe, {"META_API_KEY": "left over"})
