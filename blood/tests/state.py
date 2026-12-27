"""Gives the daemon in Rust and the one in Blood the same commands, and compares what they say and keep.

    python state.py <crucibled.exe in Rust> <crucibled.exe in Blood> <folder of its own>

Windows only, takes a few seconds, and ends with 1 if something differs. Both are killed in between, so what they
answered has to be there again. The folder must be empty or not there.
"""
import json
import os
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
RUST, BLOOD, ROOT = map(os.path.abspath, sys.argv[1:4])
# What one of them always writes and the other one leaves out. A reader fills in the same.
USUAL = {"own_actions": False, "stays": False, "lost": False, "extras": {}, "moved": False, "was_away": False, "ahead": False}


def wire(daemon, folder):
    """The client of boundary.py for this daemon."""
    source = open(os.path.join(HERE, "boundary.py"), encoding="utf-8").read()
    space = {"__name__": "boundary"}
    argv, sys.argv = sys.argv, ["boundary.py", daemon, folder]
    exec(compile(source, "boundary.py", "exec"), space)
    sys.argv = argv
    return space


def number(kind, at):
    return "01900000-0000-7000-8000-%04x%08x" % (kind, at)


P1, P2 = number(1, 1), number(1, 2)
T1, T2, T3 = (number(2, at) for at in (1, 2, 3))
TURN = number(3, 1)
AWAY = "C:\\nowhere\\at all"


def pull(number, title):
    return {"pull": {"number": number, "title": title, "url": "https://example.com/%d" % number, "state": "Open"}}


def issue(number):
    return {"issue": {"number": number, "title": "It fails", "url": "https://example.com/i/%d" % number}}


def commands(there):
    def add(id, name, root):
        return {"command": "add_project", "id": id, "name": name, "root": root}

    def create(id, **more):
        return {"command": "create_thread", "id": id, "account": "claude", "workdir": AWAY, **more}

    def project(command, id=P1, **more):
        return {"command": command, "project": id, **more}

    def thread(command, id=T1, **more):
        return {"command": command, "thread": id, **more}

    action = {"name": "Test", "command": "cargo test"}
    long = {"name": "Run", "command": "x", "sign": "build", "keys": "ctrl-1", "page": "http://localhost", "ends": True}
    terms = {"settle": 1, "clean": 0, "chores": {"way": "saver", "fetch": 0}, "idle": "never"}
    return [
        add(P1, "One", there),
        add(P1, "Again", AWAY),
        add(P2, "Same folder", there),
        add(P2, " ", AWAY),
        add(P2, "Zwei \u00e4\u4e2d \"x\"\n", AWAY),
        project("rename_project", name="  Eins  "),
        project("rename_project", name="   "),
        project("rename_project", T1, name="x"),
        project("set_icon", icon={"kind": "letters", "text": "AB", "color": "blue"}),
        project("set_icon", P2, icon={"kind": "icon", "name": "Bad Name", "color": "red"}),
        project("set_icon", P2, icon={"kind": "file", "path": "a.png"}),
        project("set_icon", P2),
        project("pin_project", pinned=True),
        project("archive_project", P2, archived=True),
        project("keep_builds", keep=True),
        project("track_folders", folders=[{"path": "C:\\x", "name": "X"}]),
        project("track_folders", folders=[{"path": "C:\\x", "name": "X"}, {"path": "C:\\x", "name": "Y"}]),
        project("track_folders", folders=[{"path": "C:\\x", "name": " "}]),
        project("set_actions", actions=[action, long]),
        project("set_actions", actions=[action, action]),
        project("set_actions", P2, actions=[]),
        project("share_actions", P2),
        project("agree_to_setup", setup={"setup": "npm i"}),
        project("trust_project", trusted=True),
        project("trust_project", P2, trusted=True),
        project("agree_to_setup", setup={"setup": "npm i", "copy": [".env"]}),
        project("agree_to_setup", P2, setup={}),
        {"command": "set_terms", "terms": terms},
        create(T1, project=P1),
        create(T1, project=P1),
        create(T2, project=P2, model="opus", effort="high", mode="full"),
        create(T3, project=number(1, 9)),
        create(T3, project=P1, account="nobody"),
        create(T3, project=P1, workdir=""),
        create(T3, project=P1, base="main"),
        create(T3, workdir=""),
        thread("rename", title="  A title "),
        thread("rename", title=" "),
        thread("rename", number(2, 9), title="x"),
        thread("configure", model=None, effort="low", mode="read_only"),
        thread("set_extras", extras={"speed": "fast"}),
        thread("set_extras", T2, extras={}),
        thread("keep_files", turn=TURN, keep=True),
        thread("keep_files", T2, turn=TURN, keep=True),
        thread("keep_files", T2, turn=TURN, keep=False),
        thread("pin", pinned=True),
        thread("snooze", until=5),
        thread("snooze", until=None),
        thread("snooze", T2, until=2**53),
        thread("set_state", state="settled"),
        thread("set_state", state="archived"),
        thread("set_state", state="active"),
        thread("set_state", T3, state="archived"),
        thread("mark_unread"),
        thread("mark_unread", T2),
        thread("mark_read", T2),
        thread("settle_alone", on=False),
        thread("link", T2, project=P1, item=pull(4, "One")),
        thread("link", T2, project=P1, item=issue(4)),
        thread("link", T2, project=P1, item=pull(4, "Two")),
        thread("link", T2, project=number(1, 9), item=issue(4)),
        thread("unlink", T2, link={"project": P1, "issue": True, "number": 4}),
        thread("unlink", T2, link={"project": P1, "issue": True, "number": 5}),
        thread("work_on", T2, on={"machine": "atlas"}),
        thread("work_on", T2, on={"machine": "atlas", "vm": "one"}),
        thread("work_on", T2, on=None),
        thread("onward", T2, to={"machine": "atlas", "template": "bob", "why": "It needs Windows.", "first": "Build it."}),
        thread("onward", T2, to={"machine": "atlas", "vm": "one"}),
        thread("onward", T2, to={"back": True, "why": "It is done.", "first": "Go on."}),
        thread("onward", T2),
        thread("told", T2, told=["a"], since=1),
        thread("watch", T2, on=True),
        thread("watch", T2, on=True),
        thread("told", T2, told=["b", "a", "b"], since=9007199254740000),
        thread("watch", T2, on=False),
        thread("resume", T2, turn=TURN, resumes=True),
        thread("go_back", T2, turn=TURN),
        thread("go_back", T2, turn=None),
        thread("go_back", T3, turn=TURN),
        {"command": "fork", "id": T3, "thread": T2},
        {"command": "fork", "id": T3, "thread": T3},
        thread("merge_back", T2),
        {"command": "set_defaults", "defaults": {
            "start": {"model": {"account": "claude", "model": "opus", "extras": {"speed": "fast"}}, "mode": "full", "apart": True},
            "projects": {P1: {"browser": False}, P2: {}}, "later": [{"after": 0}, {"at": ["friday", 5000]}] * 5,
            "folder": "~/code", "profiles": [{"id": number(5, 1), "name": " Work \u0007"}, {"id": number(5, 2), "name": " "}],
            "profile": number(5, 2), "videos": {"smooth": True}, "actions": [action]}},
        {"command": "set_defaults", "defaults": {"fallback": {"account": "codex", "model": "x", "effort": "low"}, "profile": number(5, 1),
                                                 "profiles": [{"id": number(5, 1), "name": "A"}], "actions": [action, action]}},
        {"command": "set_defaults", "defaults": {}},
        {"command": "set_trees", "trees": {"folder": "trees"}},
        {"command": "set_trees", "trees": {"folder": " C:/trees ", "remote": False, "submodules": "top", "clearing": {"idle": 0, "keep": "tracked"},
                                           "projects": {P1: {"remote": True, "clearing": "never"}, P2: {}}, "shots": 0, "logs": 9999}},
        {"command": "set_trees", "trees": {"folder": "~/trees", "clearing": {"deleted": True, "settled": 0},
                                           "projects": {P1: {"submodules": "none", "clearing": {"rules": {"idle": 0}}}}}},
        {"command": "set_trees", "trees": {"folder": "C:/trees", "shots": None}},
        {"command": "set_repos", "repos": {"pull": True, "strip": False, "way": "squash", "offered": {"github": False, "gitlab": True, "azure": False},
                                           "hosts": {"github.com": {}, "a.example": {"off": True, "owners": {"me": "x"}}},
                                           "projects": {P1: {"way": "rebase"}, P2: {}}}},
        {"command": "set_repos", "repos": {}},
        project("trust_project", trusted=False),
        project("remove_project"),
        thread("set_state", state="archived"),
        project("remove_project"),
        project("remove_project"),
        thread("delete_thread"),
        thread("delete_thread"),
        project("pin_project", "no id", pinned=True),
        {"command": "add_project", "id": P1},
    ]


def even(it, folder, times):
    """Without what has to differ: when it was, and where the daemon keeps its data."""
    if isinstance(it, dict):
        return {
            key: times.setdefault(key, "a time") if key in ("created", "updated", "settled", "revived", "at", "since") and value
            else "a folder" if key == "folder" and value
            else {kind: (it["number"], it["title"]) for kind, it in value.items()} if key == "item"
            else even(value, folder, times)
            for key, value in it.items()
            if not (key in USUAL and value == USUAL[key])
        }
    if isinstance(it, list):
        return [even(value, folder, times) for value in it]
    return it.replace(folder, "<data>") if isinstance(it, str) else it


def story(name, daemon):
    """Everything the daemon said, in order."""
    folder = os.path.join(ROOT, name)
    os.makedirs(folder)
    there = os.path.join(ROOT, "there")
    os.makedirs(there, exist_ok=True)
    space = wire(daemon, folder)
    told = []

    def tell(what, it):
        told.append((what, even(it, folder, {})))

    process, client, _ = space["start"]()
    try:
        watcher = space["Client"]()
        # What comes next is about nothing but these commands.
        first = watcher.ask("subscribe")
        tell("begins", first["ok"])
        for at, body in enumerate(commands(there)):
            message = {"id": 1000 + at, "call": "run", "command": number(9, at + 1), "body": body}
            for _ in range(2 if at == 0 else 1):
                client.send(message)
                while (answer := client.next())["id"] != message["id"]:
                    pass
                if "err" in answer and answer["err"]["message"].startswith("malformed"):
                    answer["err"]["message"] = "malformed"
                tell(json.dumps(body), {key: answer[key] for key in answer if key in ("ok", "err")})
        last = max(it["ok"]["seq"] for _, it in told[1:] if "ok" in it)
        while (message := watcher.next())["message"] != "event" or message["seq"] <= last:
            if message["message"] == "event":
                tell("event", message)
                if message["seq"] == last:
                    break
        # As if the power went out for the program, but not for the computer.
        process.kill()
        process.wait()
        process, client, _ = space["start"]()
        tell("after a restart", client.ask("subscribe")["ok"])
        client = space["Client"]()
        client.send({"id": 1, "call": "subscribe", "after": last - 3})
        while (message := client.next())["message"] != "terminals":
            tell("caught up", message)
            if message["message"] == "event" and message["seq"] == last:
                break
        client.send({"id": 2, "call": "conversation", "thread": T2})
        while (message := client.next()).get("id") != 2:
            pass
        tell("conversation", message)
        client.ask("shutdown")
        process.wait(20)
    finally:
        if process.poll() is None:
            process.kill()
    return told


def crash(name, daemon):
    """Kills the daemon while it works. What it confirmed has to be there, and nothing may be there twice."""
    folder = os.path.join(ROOT, name + " crash")
    os.makedirs(folder)
    space = wire(daemon, folder)
    process, client, _ = space["start"]()
    many = [
        {"command": "create_thread", "id": number(2, at), "account": "claude", "workdir": AWAY}
        if at % 2 == 0 else {"command": "rename", "thread": number(2, at - 1), "title": "Title %d" % at}
        for at in range(4000)
    ]

    def run(at):
        client.send({"id": 1000 + at, "call": "run", "command": number(9, at + 1), "body": many[at]})

    def heard():
        while (answer := client.next()).get("id", 0) < 1000:
            pass
        return answer["ok"]["seq"]

    began = time.perf_counter()
    for at in range(500):
        run(at)
        assert heard() == at + 1
    each = (time.perf_counter() - began) / 500
    # Now many wait at once, and nobody knows which one it is at when it ends.
    for at in range(500, 1500):
        run(at)
    sure = [heard() for _ in range(300)][-1]
    process.kill()
    process.wait()
    process, client, _ = space["start"]()
    try:
        found = client.ask("subscribe")["ok"]
        titles = {it["id"]: it["title"] for it in found["overview"]["threads"]}
        there = found["seq"]
        expected = {number(2, at): "Title %d" % (at + 1) if at + 1 < there else "" for at in range(0, there, 2)}
        fine = there >= sure and titles == expected
        # Whoever got no answer asks again, and nothing happens twice.
        for at in range(sure - 5, 1500):
            run(at)
            fine = heard() == at + 1 and fine
        client.ask("shutdown")
        process.wait(20)
    finally:
        if process.poll() is None:
            process.kill()
    print("%s: confirmed %d, found %d after the crash, %s; %.0f us for each command"
          % (name, sure, there, "all well" if fine else "WRONG", each * 1e6))
    return fine


def sleepy(name, daemon):
    """One that listens does not read, another one leaves. Neither may keep the others waiting."""
    folder = os.path.join(ROOT, name + " sleepy")
    os.makedirs(folder)
    space = wire(daemon, folder)
    process, client, _ = space["start"]()
    try:
        sleeps, leaves = space["Client"](), space["Client"]()
        sleeps.ask("subscribe")
        leaves.ask("subscribe")

        def run(at, body):
            client.send({"id": 1000 + at, "call": "run", "command": number(9, at + 1), "body": body})
            while (answer := client.next()).get("id") != 1000 + at:
                pass
            assert "ok" in answer, answer

        run(0, {"command": "create_thread", "id": T1, "account": "claude", "workdir": AWAY})
        run(1, {"command": "rename", "thread": T1, "title": "x" * 300_000})
        slowest = 0
        for at in range(2, 302):
            if at == 50:
                leaves.pipe.close()
            began = time.perf_counter()
            run(at, {"command": "pin", "thread": T1, "pinned": at % 2 == 0})
            slowest = max(slowest, time.perf_counter() - began)
        seen, missed = 0, False
        while seen < 302 and not missed:
            message = sleeps.next()
            if message["message"] == "event":
                fine = message["seq"] == seen + 1
                seen += 1
                assert fine, "an event is missing without a word"
            missed = message["message"] == "lagged"
        again = sleeps.ask("subscribe")["ok"]
        fine = again["seq"] == 302
        client.ask("shutdown")
        process.wait(20)
    finally:
        if process.poll() is None:
            process.kill()
    print("%s: one that slept heard %d of 302 events%s, the others waited %.0f ms at most, %s"
          % (name, seen, " and that it missed some" if missed else "", slowest * 1e3, "all well" if fine else "WRONG"))
    return fine


def apart(one, other, place=""):
    """Where two answers differ."""
    if isinstance(one, dict) and isinstance(other, dict):
        for key in {**one, **other}:
            yield from apart(one.get(key, "nothing"), other.get(key, "nothing"), "%s.%s" % (place, key))
    elif isinstance(one, list) and isinstance(other, list) and len(one) == len(other):
        for at, (here, there) in enumerate(zip(one, other)):
            yield from apart(here, there, "%s[%d]" % (place, at))
    elif one != other:
        yield place, one, other


def main():
    if os.path.exists(ROOT) and os.listdir(ROOT):
        sys.exit("%s is not empty" % ROOT)
    rust, blood = story("rust", RUST), story("blood", BLOOD)
    differ = len(rust) != len(blood)
    for (what, one), (_, other) in zip(rust, blood):
        for place, here, there in apart(one, other):
            differ = True
            print("DIFFERS", what[:150], "at", place, "\n  Rust ", json.dumps(here)[:300], "\n  Blood", json.dumps(there)[:300])
    print("%d answers and events, %s" % (len(rust), "some differ" if differ else "all the same"))
    fine = [crash("rust", RUST), crash("blood", BLOOD), sleepy("rust", RUST), sleepy("blood", BLOOD)]
    return int(differ or not all(fine))


if __name__ == "__main__":
    sys.exit(main())
