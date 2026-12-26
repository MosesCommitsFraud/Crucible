"""Lets both daemons make and remove worktrees for threads, and compares what they say and what is there then.

    python trees.py <crucibled.exe in Rust> <crucibled.exe in Blood> <folder with stand_in.rs built as claude.exe> <folder of its own> [part]

Windows only, needs Git, takes about a minute for all parts one after the other, and ends with 1 if something differs. Nothing is ever sent to a model.
The folder must be empty or not there.
"""
import json
import os
import re
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
PART = sys.argv.pop() if len(sys.argv) > 5 else ""
turns = {"__name__": "turns", "__file__": os.path.join(HERE, "turns.py")}
exec(compile(open(turns["__file__"], encoding="utf-8").read(), "turns.py", "exec"), turns)
P, number, GIT = (turns[it] for it in ("P", "number", "GIT"))
OTHER = number(1, 2)


class Daemon(turns["Daemon"]):
    def __init__(self, name, program):
        super().__init__(name, program)
        self.server = os.path.join(os.path.dirname(self.data), "server.git")
        subprocess.run([GIT, "init", "-q", "--bare", "-b", "main", self.server], check=True)
        self.git("remote", "add", "origin", self.server)
        self.git("push", "-qu", "origin", "main")
        self.next = 0

    def even(self, it, key=""):
        if isinstance(it, str):
            for folder in (self.server, self.data, self.work, os.path.dirname(self.data)):
                it = it.replace(folder.replace("\\", "/"), "<folder>").replace(json.dumps(folder)[1:-1], "<folder>")
            it = self.why(it)
        return super().even(it, key)

    def why(self, it):
        """The daemon in Rust adds what Windows says, in the language of the system. And which of the two outputs of a program is read first depends on the time."""
        it = re.sub(r"^(to the errors \r?\n)(.+\r?\n)$", r"\2\1", it)
        return re.sub(r"(could not delete [^:]*):.*", r"\1", it)

    def tree(self, at):
        return os.path.join(self.data, "worktrees", "work-" + number(2, at)[-8:])

    def inside(self, at, *arguments):
        done = subprocess.run([GIT, "-C", self.tree(at), *arguments], env=self.space["ENVIRONMENT"], capture_output=True)
        return (done.stdout + done.stderr).decode(errors="replace").strip()

    def put(self, at, path, text):
        path = os.path.join(self.tree(at), path)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "wb") as file:
            file.write(text.encode())

    def new(self, **more):
        self.next += 1
        self.made = self.run(command="create_thread", id=number(2, self.next), account="claude", **{"project": P, "workdir": "", **more})
        return self.next

    def looks(self, at, name):
        """What is in a worktree, and what is said of it."""
        folder, files = self.tree(at), {}
        for above, folders, names in os.walk(folder):
            folders[:] = [it for it in folders if it != ".git"]
            for it in names:
                if it != ".git" and it != "arguments":
                    path = os.path.join(above, it)
                    files[os.path.relpath(path, folder)] = open(path, "rb").read(300).decode(errors="replace")
        self.said.append(("the files of " + name, files))
        if files:
            self.said.append(("the branch of " + name, [self.inside(at, "rev-parse", "--abbrev-ref", "HEAD"), self.inside(at, "log", "--format=%s %T"), self.inside(at, "status", "--porcelain"),
                                                        self.inside(at, "worktree", "list", "--porcelain").count("locked")]))

    def work_in(self, at, text="nothing"):
        self.send(number(2, at), text)
        self.tell("conversation", thread=number(2, at))

    def tell(self, call, **more):
        answer = super().tell(call, **more)
        if call == "conversation":
            # How the output of a command is cut depends on the time.
            answer.pop("seq", None)
        return answer


def begun(d):
    d.begin()
    d.run(command="add_project", id=P, name="One", root=d.work)


def refusals(d):
    d.new(branch="x")
    d.run(command="trust_project", project=P, trusted=True)
    plain = d.new(workdir=d.work)
    for more in ({"base": "main"}, {"branch": "x", "project": None}, {"beside": number(2, plain)}, {"beside": number(2, 99)},
                 {"origin": {"thread": number(2, plain), "turn": P}}, {"origin": {"thread": number(2, plain), "turn": P}, "branch": "y", "base": "main"},
                 {"origin": {"thread": number(2, 98), "turn": P}, "branch": "y"}):
        d.new(**more)
    d.work_in(plain, "write kept.txt before")
    d.tell("remove_worktree", thread=number(2, plain), discard=False)
    for branch in ("a..b", "taken", "main"):
        if branch == "taken":
            d.git("branch", "taken")
            d.git("worktree", "add", "-q", os.path.join(os.path.dirname(d.data), "elsewhere"), "taken")
        d.work_in(d.new(branch=branch))
    d.work_in(d.new(branch="lost", base="not there"))
    return plain


def simple(d, plain):
    one = d.new(branch="crucible/one")
    d.tell("changes", thread=number(2, one), span={"kind": "all"})
    d.tell("remove_worktree", thread=number(2, one), discard=False)
    d.work_in(one, "write a.txt in the worktree")
    d.looks(one, "a new branch")
    d.tell("changes", thread=number(2, one), span={"kind": "all"})
    beside = d.new(beside=number(2, one))
    d.work_in(beside, "write b.txt beside")
    d.looks(beside, "nothing, since it is beside")
    # What the server has meanwhile.
    clone = os.path.join(os.path.dirname(d.data), "clone")
    run = lambda *it: subprocess.run([GIT, *it], check=True, env=d.space["ENVIRONMENT"], capture_output=True)
    run("clone", "-q", d.server, clone)
    open(os.path.join(clone, "theirs.txt"), "w").write("from the server")
    run("-C", clone, "add", "-A")
    run("-C", clone, "commit", "-qm", "Theirs")
    run("-C", clone, "push", "-q")
    run("-C", clone, "push", "-q", "origin", "main:pushed")
    for name, more in (("the server", {"branch": "s1"}), ("here", {"branch": "s2", "remote": False}), ("a base here", {"branch": "s3", "base": "taken"}),
                       ("a base there", {"branch": "s4", "base": "origin/main"}), ("a commit", {"branch": "s5", "base": d.git("rev-parse", "main")})):
        at = d.new(**more)
        d.work_in(at)
        d.looks(at, name)
    # It follows none, but the server has one of its name.
    d.git("branch", "--no-track", "alone", "main")
    run("-C", clone, "push", "-q", "origin", "main:alone")
    at = d.new(branch="s6", base="alone")
    d.work_in(at)
    d.looks(at, "a base that follows none")
    d.git("fetch", "-q")
    d.git("branch", "known")
    for branch in ("pushed", "known"):
        at = d.new(branch=branch)
        d.work_in(at)
        d.looks(at, "the branch " + branch)
    turn = d.turns[number(2, plain)]["id"]
    d.write("later.txt", "not back then")
    for name, more in (("back then", {"branch": "o1"}), ("no such turn", {"branch": "o2"})):
        at = d.new(origin={"thread": number(2, plain), "turn": turn if name == "back then" else P}, **more)
        d.work_in(at)
        d.looks(at, name)
    return one


def setups(d):
    for file, text in (("conductor.json", {"scripts": {"setup": "echo $CONDUCTOR_ROOT_PATH", "archive": ["a", "b"]}}), (".cursor/worktrees.json", {"setup-worktree": ["x", "y"]}),
                       (".superset/config.json", {"setup": ["one", "two"], "teardown": "three"})):
        d.write(file, json.dumps(text))
        d.tell("worktree_setup", project=P)
        os.remove(os.path.join(d.work, file))
    d.write(".worktreeinclude", "# these\n.env\n/deep/x.txt\n*.key\nfolder/\n")
    d.tell("worktree_setup", project=P)
    os.remove(os.path.join(d.work, ".worktreeinclude"))
    d.tell("worktree_setup", project=P)
    d.write("local.log", "ignored here\n")
    d.write("sub/local.log", "also\n")
    setup = {"setup": "echo %CRUCIBLE_PROJECT%&&echo made>made.log&&echo to the errors 1>&2", "copy": ["local.log", "sub/local.log", "../out", "seed.txt", "not there"], "cleanup": "echo gone>%CRUCIBLE_PROJECT%\\cleaned.log"}
    d.tell("save_worktree_setup", project=OTHER, setup=setup)
    d.tell("save_worktree_setup", project=P, setup=setup)
    d.tell("worktree_setup", project=P)
    d.said.append(("the file", open(os.path.join(d.work, ".crucible/worktree.json"), "rb").read().decode()))
    at = d.new(branch="setup1")
    d.work_in(at)
    d.looks(at, "a setup")
    # What is only there because of the setup is not lost.
    d.tell("remove_worktree", thread=number(2, at), discard=False)
    os.remove(os.path.join(d.tree(at), "made.log")) if os.path.exists(os.path.join(d.tree(at), "made.log")) else None
    os.remove(os.path.join(d.tree(at), "arguments")) if os.path.exists(os.path.join(d.tree(at), "arguments")) else None
    d.tell("remove_worktree", thread=number(2, at), discard=False)
    d.said.append(("it is gone", [os.path.exists(d.tree(at)), os.path.exists(os.path.join(d.work, "cleaned.log")), d.git("branch", "--list", "setup1")]))
    d.work_in(at)
    d.looks(at, "a setup, made again")
    d.run(command="set_actions", project=P, actions=[{"name": "First", "command": "echo first", "on_worktree": True, "first": True}])
    d.work_in(d.new(branch="setup2"))
    d.write(".crucible/worktree.json", json.dumps({"setup": "echo somebody changed it"}))
    d.work_in(d.new(branch="setup3"))
    d.run(command="set_actions", project=P, actions=[])
    d.tell("save_worktree_setup", project=P, setup={"setup": "echo oh no&&exit 3"})
    at = d.new(branch="setup4")
    d.work_in(at)
    d.tell("save_worktree_setup", project=P, setup={"setup": "echo better now"})
    d.work_in(at)
    d.tell("save_worktree_setup", project=P, setup={"setup": "ping -n 30 127.0.0.1 >nul"})
    at = d.new(branch="setup5")
    thread = number(2, at)
    d.run(command="send", thread=thread, text="nothing")
    d.until(lambda: any(kind == "event" and it["event"] == "item" and it["data"].get("item", it["data"]).get("thread", thread) == thread and "ping" in json.dumps(it) for kind, it in d.told[-6:]), "the setup runs")
    began = time.perf_counter()
    d.tell("remove_worktree", thread=thread, discard=True)
    d.run(command="stop", thread=thread)
    d.until(lambda: d.rests(thread), "the setup was stopped")
    d.said.append(("that was fast", time.perf_counter() - began < 5))
    d.tell("conversation", thread=thread)
    d.tell("save_worktree_setup", project=P, setup={})
    d.tell("worktree_setup", project=P)
    d.work_in(at)


def removals(d, one):
    thread = number(2, one)
    d.tell("remove_worktree", thread=thread, discard=False)
    d.inside(one, "add", "-A")
    d.inside(one, "commit", "-qm", "All of it")
    d.inside(one, "switch", "-q", "--detach")
    d.put(one, "a.txt", "more")
    d.inside(one, "commit", "-qam", "On no branch")
    d.put(one, "clone/file.txt", "x")
    for it in (["init", "-q", "clone"], ["-C", "clone", "add", "-A"], ["-C", "clone", "commit", "-qm", "Inside"]):
        d.inside(one, *it)
    d.inside(one, "init", "-q", "--bare", "bare.log")
    d.tell("remove_worktree", thread=thread, discard=False)
    d.inside(one, "worktree", "lock", "--reason", "mine", ".")
    d.tell("remove_worktree", thread=thread, discard=True)
    d.inside(one, "worktree", "unlock", ".")
    # Something in there is open, so that all of it stays.
    with open(os.path.join(d.tree(one), "a.txt")):
        d.tell("remove_worktree", thread=thread, discard=True)
    d.looks(one, "what could not be removed")
    outside = os.path.join(os.path.dirname(d.data), "outside")
    os.makedirs(outside)
    open(os.path.join(outside, "keep.txt"), "w").write("keep")
    subprocess.run(["cmd", "/c", "mklink", "/J", os.path.join(d.tree(one), "link"), outside], check=True, capture_output=True)
    d.begins(thread, "hang", "running")
    d.tell("remove_worktree", thread=thread, discard=True)
    d.run(command="stop", thread=thread)
    d.until(lambda: d.rests(thread), "it stopped")
    d.tell("remove_worktree", thread=thread, discard=True)
    d.said.append(("what a link leads to", os.listdir(outside)))
    d.said.append(("the worktrees", sorted(os.listdir(os.path.join(d.data, "worktrees")))))
    d.tell("remove_worktree", thread=thread, discard=False)
    d.work_in(one)
    d.looks(one, "a worktree made again")


def submodule(d):
    library = os.path.join(os.path.dirname(d.data), "library")
    run = lambda *it: subprocess.run([GIT, *it], check=True, env=d.space["ENVIRONMENT"], capture_output=True)
    run("init", "-qb", "main", library)
    open(os.path.join(library, "lib.txt"), "w").write("lib")
    run("-C", library, "add", "-A")
    run("-C", library, "commit", "-qm", "Library")
    d.git("config", "--global", "protocol.file.allow", "always")
    d.git("-c", "protocol.file.allow=always", "submodule", "add", "-q", "../library", "lib")
    d.git("commit", "-qam", "With a library")
    at = d.new(branch="sub", remote=False)
    d.work_in(at)
    d.looks(at, "one with a submodule")
    d.put(at, "lib/new.txt", "new")
    d.tell("remove_worktree", thread=number(2, at), discard=False)
    d.inside(at, "-C", "lib", "add", "-A")
    d.inside(at, "-C", "lib", "commit", "-qm", "Mine")
    d.tell("remove_worktree", thread=number(2, at), discard=False)
    for which in ("top", "none"):
        d.run(command="set_trees", trees={"submodules": which})
        at = d.new(branch="sub-" + which, remote=False)
        d.work_in(at)
        d.looks(at, "submodules: " + which)


def story(d):
    begun(d)
    plain = refusals(d)
    if PART in ("removals", ""):
        removals(d, simple(d, plain))
    if PART in ("setups", ""):
        setups(d)
    if PART in ("submodule", ""):
        submodule(d)
    d.run(command="delete_thread", thread=number(2, plain))
    end = time.perf_counter() + 5
    while d.git("for-each-ref", "refs/crucible/" + number(2, plain)) and time.perf_counter() < end:
        time.sleep(0.05)
    d.said.append(("what was kept", d.kept()))
    d.said.append(("the branches", d.git("for-each-ref", "--format=%(refname) %(tree)", "refs/heads")))
    d.said.append(("the threads", [d.threads[it] for it in sorted(d.threads)]))
    d.end()


if __name__ == "__main__":
    turns["Daemon"], turns["story"] = Daemon, story
    sys.exit(turns["main"]())
