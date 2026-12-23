"""Has the daemon in Rust and the one in Blood search what was said and count what was used, and compares what they say.

    python usage.py <crucibled.exe in Rust> <crucibled.exe in Blood> <folder with stand_in.rs built as claude.exe> <folder of its own>

Windows only, takes a few seconds, and ends with 1 if something differs. The records of the agents are made up here.
"""
import json
import os
import shutil
import sqlite3
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
source = open(os.path.join(HERE, "agent.py"), encoding="utf-8").read()
space = {"__name__": "agent", "__file__": os.path.join(HERE, "agent.py")}
exec(compile(source, "agent.py", "exec"), space)
ROOT, thread, P = space["ROOT"], space["thread"], space["P"]
NOW = int(time.time() * 1000)
DAY = 86_400_000


def stamp(at):
    return time.strftime("%Y-%m-%dT%H:%M:%S", time.gmtime(at // 1000)) + ".%03dZ" % (at % 1000)


def asked(at):
    return {"type": "user", "timestamp": stamp(at), "message": {"role": "user", "content": "hush"}}


def answered(at, name, model="claude-opus-5-5-20261001", session="s1", **more):
    usage = {"input_tokens": 10, "output_tokens": 200, "cache_read_input_tokens": 3000, "cache_creation_input_tokens": 400, "cache_creation": {"ephemeral_1h_input_tokens": 100}, **more}
    return {"type": "assistant", "timestamp": stamp(at), "sessionId": session, "cwd": "C:\\work\\one", "requestId": "r" + name, "message": {"id": "m" + name, "model": model, "usage": usage}}


def write(path, lines, how="w"):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, how, encoding="utf-8", newline="\n") as file:
        file.write("".join((it if isinstance(it, str) else json.dumps(it, separators=(",", ":"))) + "\n" for it in lines))


def records(home):
    at = NOW - 5 * DAY
    claude = os.path.join(home, ".claude", "projects")
    write(os.path.join(claude, "one", "a.jsonl"), [
        asked(at), answered(at + 1000, "1"), answered(at + 2000, "1", output_tokens=350), asked(at + 3000), asked(at + 3500), answered(at + 4000, "2", model="claude-sonnet-5-5"),
        answered(at + 5000, "3", speed="fast"), {**answered(at + 6000, "4"), "isSidechain": True}, answered(at + 2 * DAY, "5", model="claude-new-1"), answered(at + 2 * DAY + 1, "6", model="mine"),
        answered(at + 2 * DAY + 2, "7", model="preview"), "not json \"usage\"", {**answered(at + 7000, "8"), "costUSD": 1.5}, answered(at + 8000, "9", model="listed-1")])
    # Goes on from the first one, so it begins with a copy of it.
    write(os.path.join(claude, "two", "deep", "b.jsonl"), [asked(at), answered(at + 1000, "1", session="s2", output_tokens=350), answered(at + 9000, "20", session="s2")])
    write(os.path.join(claude, "old.jsonl"), [answered(at - 100 * DAY, "30", session="s3")])
    os.utime(os.path.join(claude, "old.jsonl"), (1_700_000_000, 1_700_000_000))
    write(os.path.join(claude, "one", "note.txt"), [answered(at, "40")])

    def line(at, kind, **payload):
        return {"timestamp": stamp(at), "type": kind, "payload": payload}

    def count(at, *numbers):
        total = dict(zip(("input_tokens", "cached_input_tokens", "output_tokens", "reasoning_output_tokens"), numbers))
        return line(at, "event_msg", type="token_count", info={"total_token_usage": total, "last_token_usage": total})
    write(os.path.join(home, ".codex", "sessions", "2026", "x.jsonl"), [
        line(at, "session_meta", id="c1", cwd="C:\\work\\two"), line(at, "turn_context", cwd="C:\\work\\two", model="gpt-6.2-sol", effort="high"),
        line(at + 1, "event_msg", type="user_message", message="hush"), count(at + 1000, 1000, 400, 50, 20), count(at + 2000, 2500, 900, 90, 30)])


def much(d):
    """Puts more messages into the database than are looked through at once, so that a search learns where words are not."""
    db = sqlite3.connect(os.path.join(d.data, "state.db" if d.name == "rust" else "blood.db"))
    at = db.execute("SELECT max(position) FROM items").fetchone()[0]
    for i in range(1, 1201):
        text = "message %d says %s" % (i, "seldom" if i in (3, 700) else "nothing new")
        id = "%08x-0000-7000-8000-%012x" % (i, i)
        data = json.dumps({"id": id, "thread": thread(1), "turn": id, "created": NOW, "kind": "text", "text": text}, separators=(",", ":"))
        db.execute("INSERT INTO items(position, id, thread, data) VALUES(?, ?, ?, ?)", (at + i, id, thread(1), data))
        if d.name == "rust":
            db.execute("INSERT INTO said(rowid, text) VALUES(?, ?)", (at + i, text))
        else:
            db.execute("INSERT INTO said(position, thread, item, own, text) VALUES(?, ?, ?, 0, ?)", (at + i, thread(1), id, text))
    db.commit()
    db.close()


def story(d):
    home = d.space["ENVIRONMENT"]["USERPROFILE"]
    records(home)
    rate = {"input": 1e-6, "output": 2e-6, "read": 1e-7, "write": 1.25e-6, "long": 2e-6}
    # Fresh, so that nothing is fetched.
    write(os.path.join(d.data, "model-prices.json"), [{"at": NOW + DAY, "models": {"listed-1": {"short": {"usual": rate, "fast": {**rate, "input": 5e-6}}}}, "unheard": ["claude-new-1", "nobody", "mine", "preview", "beta"]}])
    # And if something wants to after all, it finds a program that fails.
    os.makedirs(os.path.join(ROOT, d.name, "beside"))
    shutil.copy(os.path.join(space["STAND_IN"], "claude.exe"), os.path.join(ROOT, d.name, "beside", "curl.exe"))
    d.space["ENVIRONMENT"]["PATH"] = os.path.join(ROOT, d.name, "beside") + ";" + d.space["ENVIRONMENT"]["PATH"]
    d.space["ENVIRONMENT"]["STAND_IN_CURL"] = os.path.join(HERE, "nothing.py")
    d.heard = []
    d.begin()

    def ask(call, **more):
        d.at += 1
        d.client.send({"id": 100000 + d.at, "call": call, **more})
        while (answer := d.client.next()).get("id") != 100000 + d.at:
            pass
        answer.pop("id")
        text = json.dumps(answer, ensure_ascii=False).replace(json.dumps(home)[1:-1], "<home>")
        answer = json.loads(text)
        sessions = {}
        for use in answer.get("ok", {}).get("uses", []):
            use["sessions"] = sorted(sessions.setdefault(it, len(sessions)) for it in use["sessions"])
        for turn in answer.get("ok", {}).get("turns", []):
            turn["at"] = "a time"
        d.heard.append((json.dumps([call, more]), rounded(d.even(answer))))
        return answer

    d.run(command="add_project", id=P, name="One", root=d.work)
    d.run(command="trust_project", project=P, trusted=True)
    for at in range(1, 6):
        more = {2: {"model": "claude-opus-4-6"}, 3: {"model": "opus"}, 4: {"model": "nobody"}, 5: {"model": "preview"}}.get(at, {})
        d.run(command="create_thread", id=thread(at), project=P, account="claude", workdir=d.work, mode="full", **more)
    d.send(thread(1), "Grüße aus Évreux, und noch ein Wort\nzweite Zeile mit WORT und " + "lang " * 60 + "Ende")
    for at in range(2, 6):
        d.send(thread(at), "Wort %d" % at)
        d.send(thread(at), "tools")
    d.run(command="set_extras", thread=thread(3), extras={"speed": "fast"})
    d.send(thread(3), "noch ein Wort")
    for text in ("a wort", "b wort", "c wort"):
        d.send(thread(2), text)
    d.begins(thread(5), "hang", "running")
    d.run(command="send", thread=thread(5), text="Neues Wort", delivery="steer")

    def search():
        for words in ("wort", "WÖRT", "evreux", "grusse wort", "grüße wort", "ende", "zz", "z", "ne", "working", " ", "", "zweite  zeile", "lang ende", "%", "\"wort\" x", "5"):
            ask("search_threads", words=words)
        ask("search_threads", words="wort", among=[thread(2), thread(4)])
        ask("search_threads", words="wort", among=[])
    search()
    d.run(command="stop", thread=thread(5))
    d.until(lambda: d.state(thread(5)) == "stopped", "it stopped")
    search()
    for since in (0, NOW + 10 * DAY):
        ask("spent", since=since)
    ask("set_prices", prices={"own": {"mine": {"input": 2.0, "output": 10.0, "cache_read": 0.5}, "claude-opus-4-6": {"input": 1.0, "output": 1.0}}, "counts_as": {"preview": "beta", "beta": "claude-opus-5-5"}})
    ask("spent", since=0)
    turn = d.turns[thread(2)]["id"]
    d.run(command="go_back", thread=thread(2), turn=turn)
    d.run(command="set_state", thread=thread(4), state="archived")
    d.run(command="delete_thread", thread=thread(4))
    ask("spent", since=0)
    search()

    month = NOW - 30 * DAY
    ask("spent_elsewhere", since=month)
    ask("count_elsewhere", account="nobody", allowed=True, since=month)
    ask("count_elsewhere", account="claude", allowed=True, since=month)
    ask("count_elsewhere", account="codex", allowed=False, since=month)
    path = os.path.join(home, ".claude", "projects", "one", "a.jsonl")
    write(path, [asked(NOW - DAY), answered(NOW - DAY + 5, "9", model="listed-1", output_tokens=900), answered(NOW - DAY + 6, "50"), '{"type":"assistant","usage" cut'], "a")
    ask("spent_elsewhere", since=month)
    ask("spent_elsewhere", since=NOW - 4 * DAY)
    os.remove(path)
    ask("spent_elsewhere", since=month)
    d.end()
    d.begin()
    ask("spent_elsewhere", since=month)
    ask("spent_elsewhere", since=0)
    write(path, [asked(NOW - DAY), answered(NOW - DAY, "60")])
    ask("spent_elsewhere", since=month)
    ask("count_elsewhere", account="claude", allowed=False, since=month)
    ask("count_elsewhere", account="claude", allowed=True, since=month)
    search()
    ask("spent", since=0)
    d.end()

    much(d)
    d.begin()
    for _ in range(2):
        for words in ("seldom", "message 3", "nowhere", "seldom nowhere", "grusse", "se"):
            ask("search_threads", words=words)
    d.send(thread(3), "seldom again")
    for words in ("seldom", "nowhere", "again"):
        ask("search_threads", words=words)
    if d.name == "blood":
        d.end()
        db = sqlite3.connect(os.path.join(d.data, "blood.db"))
        assert db.execute("SELECT count(*) FROM said_marks").fetchone()[0] > 2
        db.close()
        d.begin()
    turn = d.turns[thread(3)]["id"]
    d.run(command="go_back", thread=thread(3), turn=turn)
    ask("search_threads", words="seldom")
    d.run(command="delete_thread", thread=thread(1))
    ask("search_threads", words="seldom")
    d.end()


def rounded(it):
    if isinstance(it, dict):
        return {key: rounded(value) for key, value in it.items()}
    if isinstance(it, list):
        return [rounded(value) for value in it]
    return float("%.9g" % it) if isinstance(it, float) else it


def main():
    if os.path.exists(ROOT) and os.listdir(ROOT):
        sys.exit("%s is not empty" % ROOT)
    wrong, told = [], []
    for name, program in (("rust", space["RUST"]), ("blood", space["BLOOD"])):
        d = space["Daemon"](name, program)
        try:
            story(d)
        except Exception as error:
            wrong.append("%s: %s: %s" % (name, type(error).__name__, error))
            d.process.kill()
        it = [json.dumps([what, answer], ensure_ascii=False, sort_keys=True) for what, answer in d.heard]
        told.append(it)
        with open(os.path.join(ROOT, name + ".txt"), "w", encoding="utf-8") as file:
            file.write("\n".join(it) + "\n")
    differs = [at for at, (one, other) in enumerate(zip(*told)) if one != other]
    print("\n".join(wrong) or "both told the whole story")
    print("%d and %d things were said, %s" % (len(told[0]), len(told[1]), "%d differ, first %d" % (len(differs), differs[0]) if differs else "all the same"))
    sys.exit(1 if wrong or differs or len(told[0]) != len(told[1]) else 0)


main()
