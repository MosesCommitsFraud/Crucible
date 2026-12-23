"""Damages the databases of the daemon in Rust and of the one in Blood, and compares how they get along with that.

    python broken.py <crucibled.exe in Rust> <crucibled.exe in Blood> <folder with the stand-ins> <folder of its own>

Windows only, takes a few seconds, and ends with 1 if something differs.
"""
import itertools
import json
import os
import re
import shutil
import sqlite3
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
if __name__ == "__main__":
    source = open(os.path.join(HERE, "agent.py"), encoding="utf-8").read()
    space = {"__name__": "agent", "__file__": os.path.join(HERE, "agent.py")}
    exec(compile(source, "agent.py", "exec"), space)
    Daemon, ROOT, number, P = space["Daemon"], space["ROOT"], space["number"], space["P"]


class Broken(Daemon):
    def __init__(self, name, program):
        super().__init__(name, program)
        self.database = os.path.join(self.data, "state.db" if name == "rust" else "blood.db")
        self.backups = os.path.join(self.data, "backups")
        self.heard = []

    def start(self):
        self.process, self.client, _ = self.space["start"]()

    def ask(self, call, **more):
        self.at += 1
        self.client.send({"id": 100000 + self.at, "call": call, **more})
        while (answer := self.client.next()).get("id") != 100000 + self.at:
            pass
        answer.pop("id")
        text = json.dumps(answer, sort_keys=True)
        if call == "logs":
            text = str(len(answer["ok"]["lines"]) > 0)
        elif call == "subscribe" and answer["ok"]["reply"] != "broken":
            found = answer["ok"]["overview"]
            text = json.dumps([[it["name"] for it in found["projects"]], [it.get("title", "") for it in found["threads"]]])
        # Each says in its own words what is wrong, and knows schemas of its own.
        for detail in {answer.get("ok", {}).get("detail"), answer.get("err", {}).get("message") if answer.get("err", {}).get("reason") == "broken" else None} - {None}:
            assert detail.startswith(("database: ", "the database ", "unreadable record")), detail
            text = text.replace(json.dumps(detail), '"why"')
        self.heard.append((call, more, self.even(text)))

    def stop(self):
        self.ask("shutdown")
        self.process.wait(20)

    def damage(self, wipes):
        """Writes something else over the beginning, or over all but the beginning."""
        size = os.path.getsize(self.database)
        with open(self.database, "r+b") as file:
            file.seek(0 if wipes else 4096)
            file.write(b"\x5a" * (100 if wipes else size - 4096))

    def files(self):
        # What SQLite puts beside a copy it only looks at may stay there.
        names = [re.sub(r"damaged-\d+", "damaged", it) for it in os.listdir(self.backups) if it.endswith(".db")]
        # A copy of each day is made besides, when there is time.
        self.heard.append(("backups", {}, sorted(it for it in names if not re.match(r"daily-\d{8,}", it))))

    def order(self, sql):
        db = sqlite3.connect(self.database)
        db.executescript(sql)
        db.commit()
        db.close()


def story(d):
    d.start()
    d.run(command="add_project", id=P, name="One", root=d.work)
    d.run(command="create_thread", id=number(2, 1), project=P, account="claude", workdir=d.work)
    d.ask("restore_database", backup=None)
    d.stop()
    d.order("PRAGMA wal_checkpoint(TRUNCATE);")
    os.makedirs(d.backups, exist_ok=True)
    for name in ("daily-1000", "upgrade-3000", "other-7", "daily-x"):
        shutil.copy(d.database, os.path.join(d.backups, name + ".db"))
    with open(os.path.join(d.backups, "daily-2000.db"), "wb") as file:
        file.write(b"SQLite format 3\0" + b"\1" * 9000)
    for wipes, backups in ((True, (5, 2000, 1000)), (False, (3000,)), (True, (None,))):
        d.order("PRAGMA wal_checkpoint(TRUNCATE);")
        d.damage(wipes)
        d.start()
        for call, more in (("subscribe", {}), ("logs", {"lines": 5}), ("accounts", {}), ("run", {"command": number(9, 99), "body": {"command": "trust_project", "project": P, "trusted": True}})):
            d.ask(call, **more)
        for backup in backups:
            d.ask("restore_database", backup=backup)
            # Each says in its own words that this one is damaged too.
            if backup == 2000:
                d.heard[-1] = d.heard[-1][2][:30]
        assert d.heard[-1][2].count("restored_database"), d.heard[-1]
        try:
            while d.client.next():
                pass
            d.heard.append("the connection ends")
        except (OSError, ValueError):
            d.heard.append("the connection ends")
        heard = len(d.heard)
        for _ in range(20):
            # Rust still accepts one and drops it at once.
            d.client = d.space["Client"]()
            try:
                d.ask("subscribe")
                break
            except (OSError, ValueError, TypeError, AttributeError):
                del d.heard[heard:]
                time.sleep(0.05)
        d.stop()
        d.files()
    # From a newer version.
    d.order("PRAGMA user_version = 99;" if d.name == "rust" else "UPDATE schema SET version = 99;")
    d.start()
    d.ask("subscribe")
    d.ask("restore_database", backup=1000)
    d.stop()
    d.files()


def upgrade(d):
    """Before an older one is changed, it is copied."""
    d.order("UPDATE schema SET version = 3; ALTER TABLE turns DROP COLUMN cut; DROP TABLE said; DROP TABLE said_marks;")
    d.start()
    d.ask("subscribe")
    d.stop()
    made = [it for it in os.listdir(d.backups) if it.startswith("upgrade-")]
    assert len(made) == 1 and made != ["upgrade-3000.db"], made
    db = sqlite3.connect(os.path.join(d.backups, made[0]))
    assert db.execute("SELECT version FROM schema").fetchall() == [(3,)] and db.execute("PRAGMA integrity_check").fetchall() == [("ok",)]
    db.close()


def main():
    if os.path.exists(ROOT) and os.listdir(ROOT):
        sys.exit("%s is not empty" % ROOT)
    told = []
    for name, program in (("rust", space["RUST"]), ("blood", space["BLOOD"])):
        d = Broken(name, program)
        story(d)
        told.append(list(d.heard))
    upgrade(d)
    wrong = ["DIFFERENT\n  rust:  %s\n  blood: %s" % pair for pair in zip(*told) if pair[0] != pair[1]]
    if len(told[0]) != len(told[1]):
        wrong.append("\n".join("%s | %s" % (str(a)[:150], str(b)[:150]) for a, b in itertools.zip_longest(*told)))
        wrong.append("%d and %d answers" % (len(told[0]), len(told[1])))
    print("\n".join(wrong) if wrong else "%d answers, all the same" % len(told[0]))
    sys.exit(1 if wrong else 0)


main()
