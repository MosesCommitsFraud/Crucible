"""Lets both daemons measure what builds and worktrees take and tidy it up, and compares what they say and what is there then.

    python storage.py <crucibled.exe in Rust> <crucibled.exe in Blood> <folder with stand_in.rs built as claude.exe> <folder of its own>

Windows only, needs Git, takes about a minute and a half, since both tidy up on their own after the first minute, and ends with 1 if something
differs. Nothing is ever sent to a model. The folder must be empty or not there.
"""
import contextlib
import json
import os
import re
import shutil
import sqlite3
import subprocess
import sys
import threading
import time

HERE = os.path.dirname(os.path.abspath(__file__))
trees = {"__name__": "trees", "__file__": os.path.join(HERE, "trees.py")}
exec(compile(open(trees["__file__"], encoding="utf-8").read(), "trees.py", "exec"), trees)
turns, P, number, GIT = (trees[it] for it in ("turns", "P", "number", "GIT"))
TAG = "Signature: 8a477f597d28d172789f06886806bc55\n"
OLD = "2020-01-01T00:00:00+0000"


class Daemon(trees["Daemon"]):
    def even(self, it, key=""):
        if key in ("used", "oldest", "free", "database", "backups", "logs", "at") and isinstance(it, int):
            return "a number" if it else 0
        # The names of the folders have different lengths, and Git writes them down.
        if key == "bytes" and isinstance(it, int):
            return round(it / 5000)
        if isinstance(it, dict) and "worktrees" in it and "own" in it:
            it = dict(it, own=dict(it["own"], database=1), worktrees=sorted(it["worktrees"], key=lambda one: (-self.even(one["bytes"], "bytes"), one["path"])))
        return super().even(it, key)

    def why(self, it):
        """The daemon in Rust adds what Windows says, in the language of the system."""
        return re.sub(r"^[^:]*\(os error 2\)", "not a plain directory", super().why(it))

    def build(self, folder, size, name="target", used=None):
        """What Cargo leaves."""
        target = os.path.join(folder, name)
        os.makedirs(os.path.join(target, "debug"))
        for file, text in (("CACHEDIR.TAG", TAG), (".rustc_info.json", "{}"), ("debug/program", "x" * size), ("debug/.cargo-lock", "")):
            open(os.path.join(target, file), "w").write(text)
        return target

    def packages(self, folder, size, mark=".package-lock.json", lock="package-lock.json"):
        """What npm leaves."""
        modules = os.path.join(folder, "node_modules")
        os.makedirs(os.path.join(modules, "one"))
        open(os.path.join(modules, "one", "index.js"), "w").write("x" * size)
        for name in ("package.json", lock):
            if name:
                open(os.path.join(folder, name), "w").write("{}")
        if mark:
            time.sleep(0.05)
            open(os.path.join(modules, mark), "w").write("{}")
        return modules

    def there(self, name, *paths):
        self.said.append((name, [os.path.exists(it) for it in paths]))

    def ages(self, thread, turn, moment):
        """Something kept long ago."""
        environment = dict(self.space["ENVIRONMENT"], GIT_AUTHOR_DATE=OLD, GIT_COMMITTER_DATE=OLD)
        made = subprocess.run([GIT, "-C", self.work, "commit-tree", "HEAD^{tree}", "-m", "old"], env=environment, capture_output=True, check=True).stdout.decode().strip()
        self.git("update-ref", "refs/crucible/%s/%s/%s" % (thread, turn, moment), made)

    def outside(self):
        return os.path.dirname(self.data)


def apart(d, tree, target):
    """Build folders that threads put into the one of the project."""
    for at, name in enumerate(("alt", "try")):
        d.build(target, 400_000 - at * 100_000, name)
    d.work_in(tree, "builds cd '%s' && CARGO_TARGET_DIR=target/alt cargo build" % d.work)
    here = d.new(workdir=d.work)
    d.work_in(here, "builds cargo test --release; cargo build --target-dir target/try")
    d.tell("storage")
    # Whoever works in the project keeps what is theirs, and what may be anybody's.
    d.begins(number(2, here), "hang", "running")
    d.tell("storage")
    for name in ("", "debug", "try", "alt", "alt"):
        d.tell("clean_storage", path=os.path.join(target, name) if name else target)
    d.run(command="stop", thread=number(2, here))
    d.until(lambda: d.rests(number(2, here)), "it stopped")
    d.tell("clean_storage", path=os.path.join(target, "try"))
    d.there("the parts", *[os.path.join(target, it) for it in ("debug", "try", "alt")])


def builds(d, tree):
    d.tell("last_storage")
    leftover = os.path.join(d.data, "worktrees", "left-over")
    own, theirs, left = d.build(d.tree(tree), 2_000_000), d.build(d.work, 1_000_000), d.build(leftover, 500_000)
    inner = os.path.join(d.work, "web")
    os.makedirs(inner)
    modules = d.packages(inner, 700_000)
    # Nobody can install these again, or they are not whole.
    strange = os.path.join(d.work, "strange")
    os.makedirs(strange)
    d.packages(strange, 300_000, mark="")
    d.write("fake/target/CACHEDIR.TAG", TAG)
    d.write("fake/target/program", "x" * 400_000)
    apart(d, tree, theirs)
    d.begins(number(2, tree), "hang", "running")
    d.tell("storage")
    for path in (own, d.work, os.path.join(d.work, ".git"), d.outside(), os.path.join(d.data, "worktrees"), os.path.join(strange, "node_modules"), os.path.join(d.work, "fake", "target"),
                 "C:\\not\\there", "", os.path.join(leftover, "..", "left-over", "target")):
        d.tell("clean_storage", path=path)
    # One that a build is in, one that Git knows, and one behind a link.
    held = open(os.path.join(theirs, "debug", ".cargo-lock"), "r+")
    import msvcrt
    held.seek(0)
    msvcrt.locking(held.fileno(), msvcrt.LK_NBLCK, 1)
    d.tell("clean_storage", path=theirs)
    held.seek(0)
    msvcrt.locking(held.fileno(), msvcrt.LK_UNLCK, 1)
    held.close()
    known = d.build(d.work, 10_000, "known")
    d.git("add", "-f", "known/CACHEDIR.TAG")
    d.tell("clean_storage", path=known)
    d.git("rm", "-q", "--cached", "known/CACHEDIR.TAG")
    shutil.rmtree(known)
    far = os.path.join(d.outside(), "far")
    os.makedirs(far)
    away = d.build(far, 20_000)
    for at, (link, to) in enumerate(((os.path.join(d.work, "link"), far), (os.path.join(d.work, "direct"), away))):
        subprocess.run(["cmd", "/c", "mklink", "/J", link, to], check=True, capture_output=True)
        d.tell("clean_storage", path=os.path.join(link, "target") if at == 0 else link)
    # A file that is changed after it was installed.
    time.sleep(0.05)
    open(os.path.join(modules, "one", "index.js"), "a").write("mine")
    d.tell("storage")
    for path in (theirs, modules, left):
        d.tell("clean_storage", path=path)
    d.there("what is left of the builds", own, theirs, modules, left, away, os.path.join(strange, "node_modules"))
    for path in (d.tree(tree), d.work, os.path.join(d.data, "worktrees"), leftover + "/x", d.outside(), ""):
        d.tell("remove_leftover", path=path, discard=True)
    open(os.path.join(leftover, "note"), "w").write("")
    d.tell("remove_leftover", path=leftover)
    d.tell("remove_leftover", path=leftover, discard=True)
    d.there("what was left over", leftover)
    d.run(command="stop", thread=number(2, tree))
    d.until(lambda: d.rests(number(2, tree)), "it stopped")
    d.tell("clean_storage", path=own)
    # One that Git knows, but no thread does.
    at = os.path.join(d.data, "worktrees", "work-stray")
    d.git("worktree", "add", "-q", "-b", "stray", at)
    open(os.path.join(at, "mine.txt"), "w").write("mine")
    d.tell("remove_leftover", path=at)
    d.tell("remove_leftover", path=at, discard=True)
    d.said.append(("the branch stays", d.git("branch", "--list", "stray")))


def rules(d, **clearing):
    return d.run(command="set_trees", trees={"clearing": clearing})


def worktrees(d):
    clean = lambda at: (d.inside(at, "add", "-A"), d.inside(at, "commit", "-qm", "All"))
    made = {}
    for name in ("merged", "dirty", "ignored", "pinned", "open", "works", "same"):
        made[name] = d.new(branch=name)
        d.work_in(made[name], "write %s.txt here" % name if name != "same" else "nothing")
        if name != "same":
            clean(made[name])
    d.put(made["dirty"], "more.txt", "not saved")
    d.put(made["ignored"], "more.log", "ignored")
    d.put(made["ignored"], "node_modules/x.js", "ignored")
    d.build(d.tree(made["merged"]), 1_500_000)
    d.tell("clear")
    d.begins(number(2, made["works"]), "hang", "running")
    d.tell("open_terminal", terminal=number(4, 1), place={"in": "thread", "thread": number(2, made["open"])}, columns=80, rows=24)
    for keep in ("any", "changes", "tracked"):
        rules(d, settled=0, keep=keep)
        for name in ("dirty", "ignored") if keep == "any" else ("merged", "open", "works") if keep == "changes" else ():
            d.run(command="set_state", thread=number(2, made[name]), state="settled")
        d.tell("clear")
        d.there("the worktrees after " + keep, *[d.tree(made[it]) for it in sorted(made)])
    d.run(command="stop", thread=number(2, made["works"]))
    d.until(lambda: d.rests(number(2, made["works"])), "it stopped")
    rules(d, unchanged=True)
    d.tell("clear")
    d.there("just made", d.tree(made["same"]))
    # A thread that goes takes its worktree along.
    rules(d, deleted=True)
    gone = {}
    for name in ("clean", "unsaved", "shared"):
        gone[name] = d.new(branch="gone-" + name)
        d.work_in(gone[name], "write %s.txt here" % name)
        if name != "unsaved":
            clean(gone[name])
    d.new(beside=number(2, gone["shared"]))
    for name in gone:
        d.run(command="delete_thread", thread=number(2, gone[name]))
    end = time.perf_counter() + 20
    while time.perf_counter() < end:
        told = d.tell("last_storage")
        d.said.pop()
        if len([it for it in told.get("tidied", []) if any(d.tree(gone[name]).lower() == it["path"].lower() for name in gone)]) == 2:
            break
        time.sleep(0.2)
    d.said.append(("what went with its thread", sorted((d.even(it["path"]), it.get("kept")) for it in told.get("tidied", []) if any(d.tree(gone[name]).lower() == it["path"].lower() for name in gone))))
    d.there("the worktrees of threads that are gone", *[d.tree(it) for it in gone.values()])


def on_its_own(d, tree, began):
    """What happens after a minute without being asked."""
    thread, other = number(2, tree), number(2, 97)
    d.ages(thread, number(3, 1), "start")
    d.ages(thread, number(3, 2), "start")
    d.ages(other, number(3, 3), "start")
    images = os.path.join(d.data, "attachments")
    os.makedirs(images, exist_ok=True)
    for name, age in (("old.png", 40), ("new.png", 1), ("sent.png", 40)):
        path = os.path.join(images, name)
        open(path, "w").write("x")
        os.utime(path, (time.time() - age * 86400,) * 2)
    file = os.path.join(images, "sent.png")
    d.run(command="send", thread=thread, text="nothing", attachments=[{"name": "sent.png", "path": file, "media": "image/png"}])
    d.until(lambda: d.rests(thread), "it was sent")
    d.kept()
    d.tell("storage")
    log = os.path.join(d.data, "crucibled.old.log")
    open(log, "w").write("old")
    os.utime(log, (time.time() - 40 * 86400,) * 2)
    d.run(command="set_trees", trees={"logs": 30})
    backups = os.path.join(d.data, "backups")
    while time.perf_counter() < began + 80 and not (os.path.isdir(backups) and any(it.startswith("daily-") for it in os.listdir(backups)) and not os.path.exists(log)):
        time.sleep(0.3)
    time.sleep(3)
    d.said.append(("what was copied", [it.split("-")[0] for it in os.listdir(backups)] if os.path.isdir(backups) else []))
    for name in os.listdir(backups) if os.path.isdir(backups) else []:
        with contextlib.closing(sqlite3.connect(os.path.join(backups, name))) as copy:
            d.said.append(("the copy", [copy.execute("PRAGMA integrity_check").fetchall(), copy.execute("SELECT count(*) FROM threads").fetchall()]))
    d.said.append(("the images", sorted(os.listdir(images))))
    d.there("the old log", log)
    d.said.append(("what was kept", d.kept()))
    d.tell("last_storage")
    # It goes on as before.
    d.send(thread, "write last.txt last")
    d.end()


def story(d):
    began = time.perf_counter()
    d.begin()
    d.run(command="add_project", id=P, name="One", root=d.work)
    d.run(command="trust_project", project=P, trusted=True)
    tree = d.new(branch="first")
    d.work_in(tree, "write a.txt in the worktree")
    builds(d, tree)
    worktrees(d)
    on_its_own(d, tree, began)


if __name__ == "__main__":
    turns["Daemon"], turns["story"] = Daemon, story
    sys.exit(turns["main"]())
