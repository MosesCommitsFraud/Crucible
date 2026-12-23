"""Lets the daemon in Rust and the one in Blood work with the same stand-in for Pi, and compares what they tell.

    python pi.py <crucibled.exe in Rust> <crucibled.exe in Blood> <folder with stand_in.rs built as pi.exe> <folder of its own>

Windows only, takes about ten seconds, and ends with 1 if something differs. Neither daemon can find the real Pi, so
nothing is ever sent to a model. The folder must be empty or not there.
"""
import json
import os
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from pair import P, compare


def is_probe(noted):
    arguments = noted[0]["arguments"]
    return "--version" in arguments or "--no-session" in arguments


def plain(noted):
    """Without Crucible's own tools, which only the daemon in Rust has, and where the extension is."""
    # One that is ended at once may not get to read these any more.
    if noted.get("told", {}).get("id") in ("crucible-3", "crucible-4"):
        return None
    arguments = noted.get("arguments", [])
    if "--extension" in arguments:
        arguments[arguments.index("--extension") + 1] = "a file"
    if noted.get("variables", {}).get("CRUCIBLE_PI"):
        said = json.loads(noted["variables"]["CRUCIBLE_PI"])
        said["servers"] = [it for it in said["servers"] if it["name"] != "crucible"]
        said["note"] = said["note"][:40]
        noted["variables"] = said
    return noted


def story(d):
    kept = os.path.join(os.path.dirname(d.notes), "sessions")

    def even(it, key=""):
        # Its names for sessions are paths, and differ from run to run.
        if isinstance(it, str) and kept in it:
            it = d.names.setdefault(it[it.index(kept):], "session %d" % len([name for name in d.names if kept in name]))
        return old(it, key)

    old, d.even = d.even, even
    d.begin()
    d.run(command="add_project", id=P, name="One", root=d.work)
    d.run(command="trust_project", project=P, trusted=True)

    one = d.make("pi", 1)
    d.send(one, "Say this first")
    d.send(one, "tools")
    d.answers(one, "ask", {"answer": "allow"}, {"answer": "deny", "reason": "Not now"})
    d.answers(one, "ask outside", {"answer": "allow"})
    d.answers(one, "extension asks", {"answer": "allow"}, {"answer": "deny"})
    d.answers(one, "question", {"answer": "choices", "choices": [["Red"]]}, {"answer": "choices", "choices": [["My own"]]}, {"answer": "choices", "choices": [[]]}, {"answer": "deny"})
    d.answers(one, "input", {"answer": "choices", "choices": [["a.txt"]]})
    d.send(one, "too late")
    d.send(one, "notify")
    for text in ("/name x", "/broken", "retry", "fail", "fail oddly", "compacts itself", "slow", "/compact nothing", "/compact keep the names"):
        d.send(one, text)
    d.turn(one, command="compact")
    d.look(one)

    two = d.make("pi", 2, model="p/one", effort="high", mode="accept_edits")
    d.send(two, "ask inside")
    d.answers(two, "ask outside", {"answer": "allow"})
    d.answers(two, "ask other", {"answer": "deny"})
    d.begins(two, "hang", "running")
    d.run(command="stop", thread=two)
    d.until(lambda: d.rests(two), "it stopped")
    d.begins(two, "ask", "waiting")
    d.run(command="stop", thread=two)
    d.until(lambda: d.rests(two), "it stopped while it asked")
    d.begins(two, "steer", "running")
    d.run(command="send", thread=two, text="and this", delivery="steer")
    d.until(lambda: d.rests(two), "it was steered")
    d.begins(two, "refuse steer", "running")
    d.run(command="send", thread=two, text="and this", delivery="steer")
    d.until(lambda: d.rests(two), "it was not steered")
    d.begins(two, "/compact slowly", "starting")
    time.sleep(0.3)
    d.run(command="stop", thread=two)
    d.until(lambda: d.rests(two), "it did not wait for it")
    d.send(two, "Right after it")
    d.look(two)

    three = d.make("pi", 3, mode="full")
    d.send(three, "own")
    d.until(lambda: d.turns[three].get("on_its_own") and d.rests(three), "its own turn is over")
    d.send(three, "moves")
    for text in ("crash", "vanish", "Again"):
        d.send(three, text)
    d.run(command="configure", thread=three, model="p/none", effort="low", mode="full")
    d.send(three, "With a model that is not there")
    d.run(command="configure", thread=three, model="nothing", effort="low", mode="full")
    d.send(three, "With an odd one")
    d.run(command="configure", thread=three, model="q/x", effort="low", mode="full")
    d.send(three, "With another one")
    d.look(three)

    four = d.make("pi", 4, mode="read_only")
    d.send(four, "Only look")
    d.send(four, "ask")
    d.send(four, "damaged")
    d.run(command="restart", thread=four)
    d.send(four, "Which colour?")
    d.send(four, "Really?")
    # The session is gone altogether.
    d.run(command="restart", thread=four)
    native = d.threads[four]["native"]
    d.until(lambda: d.rests(four), "it is written down")
    os.remove(native)
    d.send(four, "Still there?")
    d.look(four)

    # The daemon ends while they work.
    five = d.make("pi", 5)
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
    d.account("pi")
    d.as_if("pi", "broken", "old", "silent", "signed out", "only with extensions")
    d.end()


if __name__ == "__main__":
    compare("pi_side.py", story, plain, is_probe)
