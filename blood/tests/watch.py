"""Lets both daemons ask about pull requests on their own, at the same time, and compares what they do then.

    python watch.py <crucibled.exe in Rust> <crucibled.exe in Blood> <folder with stand_in.rs built as gh.exe and claude.exe> <folder of its own>

Windows only, needs Git, takes a bit more than a minute, since they look once a minute, and ends with 1 if something
differs. `gh` and the agent are stand-ins. The folder must be empty or not there.
"""
import json
import os
import sys
import re
import sqlite3
import threading
import time

HERE = os.path.dirname(os.path.abspath(__file__))
forge = {"__name__": "forge", "__file__": os.path.join(HERE, "forge.py")}
exec(compile(open(forge["__file__"], encoding="utf-8").read(), "forge.py", "exec"), forge)
P, ROOT, number = forge["P"], forge["ROOT"], forge["number"]
WATCHED, ENDED, GOES, LONE, BACK = (number(2, at) for at in range(1, 6))


def story(d, wait):
    d.begin()
    d.run(command="add_project", id=P, name="One", root=d.work)
    d.run(command="trust_project", project=P, trusted=True)
    # As if they had been like this for long.
    d.says(["pr view --json", 0, "", ""])
    for id, branch in ((WATCHED, ""), (ENDED, "ended"), (GOES, "goes"), (LONE, "lone"), (BACK, "back")):
        d.run(command="create_thread", id=id, project=P, account="claude", workdir="" if branch else d.work, **({"branch": branch, "base": "main"} if branch else {}))
        # Its worktree is only made then.
        d.send(id, "Hello")
    d.run(command="watch", thread=WATCHED, on=True)
    d.run(command="set_state", thread=BACK, state="settled")
    d.run(command="set_state", thread=BACK, state="active")
    # What a pull request is depends on the branch, which only Git knows.
    pull = {"number": 7, "title": "It", "url": "https://github.com/o/r/pull/7", "baseRefName": "main", "headRefOid": "c0ffee", "headRefName": "topic", "state": "OPEN", "isDraft": False}
    d.pulls({"ended": {**pull, "state": "MERGED", "mergedAt": "2026-12-20T12:00:00Z"}, "back": {**pull, "state": "CLOSED", "closedAt": "2026-12-20T12:00:00Z"}, "goes": pull, "lone": None})
    d.says()
    d.told.clear()
    d.questions()
    wait.wait()
    time.sleep(75)
    d.end()
    # As if all of it had been two hours ago: a worktree goes once its pull request was merged and it was left alone.
    db = sqlite3.connect(os.path.join(d.data, "state.db" if d.name == "rust" else "blood.db"))
    for table in ("threads", "turns", "items"):
        for row, data in db.execute("SELECT rowid, data FROM %s" % table).fetchall():
            db.execute("UPDATE %s SET data = ? WHERE rowid = ?" % table, (re.sub(r"\b(1[789]\d{11})\b", lambda it: str(int(it[1]) - 7200000), data), row))
    db.commit()
    db.close()
    d.begin()
    d.run(command="set_trees", trees={"clearing": {"merged": True}})
    d.said.append(("cleared", json.loads(re.sub(r'"bytes": [1-9]\d*', '"bytes": 1', json.dumps({key: it for key, it in d.client.ask("clear").items() if key != "id"})))))
    d.said.append(("the worktrees", sorted(os.listdir(os.path.join(d.data, "worktrees")))))
    d.end()


class Daemon(forge["Daemon"]):
    def pulls(self, all):
        with open(self.asked + ".pulls", "w", encoding="utf-8") as file:
            json.dump(all, file)


def main():
    if os.path.exists(ROOT) and os.listdir(ROOT):
        sys.exit("%s is not empty" % ROOT)
    wrong, told, wait = [], [None, None], threading.Barrier(2)

    def run(at, d):
        try:
            story(d, wait)
        except Exception as error:
            wrong.append("%s: %s: %s" % (d.name, type(error).__name__, error))
            wait.abort()
            d.process.kill()
        found = [["said", what, answer] for what, answer in d.said] + [["asked", it] for it in sorted(d.questions())]
        # The threads are independent of each other, and so is the order of what is told of them.
        for id in (WATCHED, ENDED, GOES, LONE, BACK):
            for _, it in d.told:
                if isinstance(it.get("data"), dict) and id in (it["data"].get("id"), it["data"].get("thread")):
                    found.append(["told", it])
        told[at] = [json.dumps(d.even(it), ensure_ascii=False, sort_keys=True) for it in found]
        with open(os.path.join(ROOT, d.name + ".txt"), "w", encoding="utf-8") as file:
            file.write("\n".join(told[at]) + "\n")

    base = forge["turns"]["base"]
    both = [threading.Thread(target=run, args=it) for it in enumerate([Daemon("rust", base["RUST"]), Daemon("blood", base["BLOOD"])])]
    for it in both:
        it.start()
    for it in both:
        it.join()
    differs = [at for at, (one, other) in enumerate(zip(*told)) if one != other]
    print("\n".join(wrong) or "both told the whole story")
    print("%d and %d things were said, %s" % (len(told[0]), len(told[1]), "%d differ, first %d" % (len(differs), differs[0]) if differs else "all the same"))
    sys.exit(1 if wrong or differs or len(told[0]) != len(told[1]) else 0)


if __name__ == "__main__":
    main()
