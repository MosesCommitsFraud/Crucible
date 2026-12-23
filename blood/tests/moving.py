"""Lets both daemons clone repositories, move threads and projects and hand threads over, and compares what they say.

    python moving.py <crucibled.exe in Rust> <crucibled.exe in Blood> <folder with stand_in.rs built as claude.exe> <folder of its own>

Windows only, needs Git, takes about half a minute, and ends with 1 if something differs. Nothing is ever sent to a model.
The folder must be empty or not there.
"""
import json
import os
import re
import shutil
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
trees = {"__name__": "trees", "__file__": os.path.join(HERE, "trees.py")}
exec(compile(open(trees["__file__"], encoding="utf-8").read(), "trees.py", "exec"), trees)
P, number, GIT = (trees[it] for it in ("P", "number", "GIT"))
AWAY = number(3, 1)
OTHER = number(1, 20)


class Daemon(trees["Daemon"]):
    def even(self, it, key=""):
        # Whoever packs two worktrees gets other commits only if the time was another one, but the packed bytes differ.
        if key in ("bundle", "sum") and it:
            return "something"
        if key == "thread" and isinstance(it, str) and it not in self.threads and not re.match(r"0+", it):
            return "a new thread"
        if isinstance(it, str):
            for folder in (json.dumps(os.path.dirname(self.data))[1:-1], os.path.dirname(self.data)):
                it = it.replace(folder, "<folder>")
            # The end of a random id. Those of the others are known.
            it = re.sub(r"(worktrees\\+work-)(?!0+\d)[0-9a-f]{8}", r"\1<random>", it)
        return super().even(it, key)

    def asks(self, call, **more):
        """Without an answer yet."""
        self.at += 1
        self.client.send({"id": 100000 + self.at, "call": call, **more})
        return 100000 + self.at

    def answered(self, id):
        while (answer := self.client.next()).get("id") != id:
            pass
        self.said.append(("later", {key: answer[key] for key in ("ok", "err") if key in answer}))

    def here(self, *path):
        return os.path.join(os.path.dirname(self.data), *path)


def clones(d):
    d.tell("reach_repository", address=d.server)
    d.tell("reach_repository", address=d.here("nothing"))
    d.tell("reach_repository", address=" ")
    d.tell("create_project", project=number(1, 10), folder=d.here("made"))
    d.tell("create_project", project=number(1, 11), folder=d.here("made"))
    d.tell("create_project", project=number(1, 11), folder=d.here("no", "parent"))
    d.tell("create_project", project=number(1, 11), folder="not whole")
    d.said.append(("a new repository", os.path.isdir(d.here("made", ".git"))))
    at = 20
    for address, folder, within in ((d.server, "one", ""), (d.server, "one", ""), (d.server, "two", "src"), (d.server, "three", "not there"), (d.server, "four", "../.."),
                                    (d.here("nothing"), "deep/er/five", ""), (d.server, "deep/er/six", ""), ("--upload-pack=touch x", "seven", ""), (" ", "eight", ""),
                                    (d.server, "seed.txt/nine", "")):
        d.tell("clone_project", project=number(1, at), address=address, folder=d.here(*folder.split("/")), within=within)
        d.said.append(("what is there of " + folder, [os.path.exists(d.here(*folder.split("/")[:it + 1])) for it in range(len(folder.split("/")))]))
        at += 1
    d.tell("clone_project", project=number(1, 40), address=d.server, folder="not whole")
    # The last ones are in a project that nobody knows, in a folder that has something else, and in its own.
    for project, address, folder in ((P, d.server, d.here("beside")), (P, d.server, d.here("beside")), (P, d.server, d.here("next").replace("\\", "/") + "/"), (P, d.server, d.here("one")), (number(1, 99), d.server, d.here("lost")),
                                     (P, d.server, d.here("made")), (P, d.here("nothing"), d.here("never")), (P, d.server, os.path.join(d.work, "within"))):
        d.tell("clone_beside", project=project, clone=number(1, 41), address=address, folder=folder)
    d.tell("project_folders", project=P)
    shutil.rmtree(os.path.join(d.work, "within"), onerror=lambda remove, path, _: (os.chmod(path, 0o700), remove(path)))
    d.run(command="track_folders", project=P, folders=[])
    d.tell("stop_clone", project=number(1, 20))
    d.tell("clones")


def moves(d):
    one = d.new(workdir=d.work)
    d.work_in(one, "write mine.txt not committed")
    it = number(2, one)
    for more in ({"branch": "a..b", "carry": True}, {"branch": None, "carry": True}):
        d.tell("move_thread", thread=it, **more)
    d.tell("move_thread", thread=it, branch=None, carry=False)
    d.tell("move_thread", thread=it, branch="mine", carry=True)
    d.looks(one, "a thread that moved with its changes")
    d.work_in(one, "say what you heard")
    d.git("checkout", "-q", "--", ".")
    d.tell("move_thread", thread=it, branch=None, carry=True)
    d.said.append(("the files at home", d.git("status", "--porcelain")))
    d.work_in(one, "say what you heard")
    two = d.new(branch="side")
    d.work_in(two, "write side.txt here")
    d.tell("switch_thread", thread=it, branch="side", create=False)
    d.tell("switch_thread", thread=it, branch="fresh", create=True)
    d.tell("switch_thread", thread=it, branch="main", create=False)
    d.tell("switch_thread", thread=it, branch="not there", create=False)
    d.tell("switch_thread", thread=it, branch="-x", create=False)
    d.tell("skip_setup", thread=number(2, two))
    d.tell("skip_setup", thread=it)
    d.tell("move_thread_to", thread=it, project=OTHER)
    d.run(command="send", thread=it, text="nobody trusts it yet")
    d.run(command="trust_project", project=OTHER, trusted=True)
    d.work_in(one, "say what you heard")
    for project in (OTHER, None, None, number(1, 99), P):
        d.tell("move_thread_to", thread=it, project=project)
        d.work_in(one, "say what you heard")
    d.tell("move_thread_to", thread=number(2, 99), project=P)
    d.begins(number(2, two), "hang", "running")
    d.tell("move_thread", thread=number(2, two), branch=None, carry=False)
    d.tell("move_thread_to", thread=number(2, two), project=OTHER)
    d.tell("switch_thread", thread=number(2, two), branch="main", create=False)
    d.tell("hand_out", thread=number(2, two), handover=AWAY)
    d.run(command="stop", thread=number(2, two))
    d.until(lambda: d.rests(number(2, two)), "it stopped")
    d.said.append(("the threads that moved", [d.threads[number(2, at)] for at in (one, two)]))
    return two


def handover(d, two):
    it = number(2, two)
    d.put(two, "more.bin", "\0\1 more")
    d.inside(two, "add", "side.txt")
    d.inside(two, "commit", "-qm", "Side")
    parcel = d.tell("hand_out", thread=it, handover=AWAY)
    d.tell("hand_out", thread=it, handover=number(3, 2))
    d.run(command="send", thread=it, text="nobody hears it")
    d.tell("hand_back", thread=it, handover=number(3, 2))
    d.tell("hand_back", thread=it, handover=AWAY)
    d.tell("handed_over", thread=it, handover=AWAY, to="there")
    parcel = d.tell("hand_out", thread=it, handover=AWAY)
    parcel = {key: it for key, it in parcel.items() if key != "ok"}
    d.tell("handed_over", thread=it, handover=AWAY, to="there")
    d.tell("handed_over", thread=it, handover=AWAY, to="elsewhere")
    d.tell("hand_back", thread=it, handover=AWAY)
    common = {"account": "claude", "from": "here", "story": "What was said"}
    d.tell("take_over", parcel={**parcel, "sum": "0"}, project=OTHER, **common)
    d.tell("take_over", parcel={**parcel, "remote": "https://example.com/a/b"}, project=P, **common)
    d.tell("take_over", parcel=parcel, project=number(1, 98), **common)
    known = set(d.threads)
    for project in (P, P, OTHER):
        d.tell("take_over", parcel=parcel, project=project, **common)
    new = next(iter(set(d.threads) - known))
    folder = d.threads[new]["workdir"]
    d.said.append(("what came", {name: open(os.path.join(folder, name), "rb").read().decode() for name in sorted(os.listdir(folder)) if os.path.isfile(os.path.join(folder, name)) and name != ".git"}))
    d.said.append(("its branch", re.sub(r"\w{8}$", "", d.threads[new]["branch"])))
    d.run(command="send", thread=new, text="too early")
    d.tell("arrived", thread=new, handover=number(3, 3))
    d.tell("arrived", thread=new, handover=AWAY)
    d.send(new, "say what you heard")
    d.tell("hand_out", thread=number(2, 99), handover=AWAY)


def folders(d):
    """What somebody at another computer picks a folder from."""
    here = d.here("picked")
    for name in ("b", "A", "ä", "Ä2", ".hidden", "$RECYCLE", "b/inside", "with space", "c.d"):
        os.makedirs(os.path.join(here, name))
    open(os.path.join(here, "file"), "w").close()
    subprocess.run(["cmd", "/c", "mklink", "/J", os.path.join(here, "link"), os.path.join(here, "b")], capture_output=True, check=True)
    for path in (here, " %s\\ " % here, here.replace("\\", "/") + "//b/./", here + "\\link", here + "\\b\\..", here + "\\file", here + "\\gone", "relative", "~else", "..", "/", "C:", "C:/", here[0] + ":\\"):
        d.tell("folder", path=path)
    for path in ("", "~", " ~/ ", "~/gone"):
        found = d.tell("folder", path=path)
        d.said[-1] = ("the folder %r" % path, [sorted(found), len(found.get("folders", []))])


def projects(d):
    d.tell("move_project", project=OTHER, root=d.here("two"))
    d.run(command="create_thread", id=number(2, 50), project=OTHER, account="claude", workdir=d.here("one"))
    trees["turns"]["time"].sleep(0.2)
    os.rename(d.here("one"), d.here("renamed"))
    d.tell("move_project", project=OTHER, root="renamed")
    d.tell("move_project", project=OTHER, root=d.here("gone"))
    d.tell("move_project", project=OTHER, root=d.here("renamed"))
    d.tell("move_project", project=number(1, 77), root=d.here("renamed"))
    d.said.append(("the thread of it", d.threads[number(2, 50)]))
    lines = len(d.tell("logs", lines=1).get("lines", []))
    d.said[-1] = ("lines of the log", lines)


def story(d):
    trees["begun"](d)
    d.run(command="trust_project", project=P, trusted=True)
    folders(d)
    clones(d)
    two = moves(d)
    handover(d, two)
    projects(d)
    d.said.append(("the branches", d.git("for-each-ref", "--format=%(refname) %(tree)", "refs/heads")))
    d.said.append(("the threads", [d.threads[it] for it in sorted(d.threads)]))
    d.end()


if __name__ == "__main__":
    trees["turns"]["Daemon"], trees["turns"]["story"] = Daemon, story
    sys.exit(trees["turns"]["main"]())
