"""Changes folders in many ways, and compares when the daemon in Rust and the one in Blood tell a window about it.

    python stirs.py <crucibled.exe in Rust> <crucibled.exe in Blood> <folder of its own>

Windows only, needs Git, takes about half a minute, and ends with 1 if something differs or is not as it should be. The
folder must be empty or not there.
"""
import ctypes
import msvcrt
import os
import shutil
import statistics
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
RUST, BLOOD, ROOT = map(os.path.abspath, sys.argv[1:4])
# How long an answer may take on a computer that is busy, and after what time none is expected any more.
LONGEST, QUIET = 20, 1.5


def number(kind, at):
    return "01900000-0000-7000-8000-%04x%08x" % (kind, at)


T, PLAIN, TREE, GONE = (number(2, at) for at in range(1, 5))


class Daemon:
    def __init__(self, name, program):
        self.name, self.root = name, os.path.join(ROOT, name)
        for part in ("data", "home", "work", "plain", "temp"):
            os.makedirs(os.path.join(self.root, part))
        self.work, self.plain, self.tree = (os.path.join(self.root, it) for it in ("work", "plain", "tree"))
        source = open(os.path.join(HERE, "boundary.py"), encoding="utf-8").read()
        space = {"__name__": "boundary", "__file__": os.path.join(HERE, "boundary.py")}
        # What it runs with is read from the arguments, and both begin at the same time.
        source = source.replace("sys.argv[1:3]", repr([program, os.path.join(self.root, "data")]))
        exec(compile(source, "boundary.py", "exec"), space)
        home = os.path.join(self.root, "home")
        with open(os.path.join(home, ".gitconfig"), "w") as file:
            file.write("[user]\n\tname = Ada\n\temail = ada@example.com\n[init]\n\tdefaultBranch = main\n")
        temp = os.path.join(self.root, "temp")
        self.environment = dict(space["ENVIRONMENT"], HOME=home, USERPROFILE=home, TEMP=temp, TMP=temp, GIT_CONFIG_NOSYSTEM="1")
        space["ENVIRONMENT"] = self.environment
        self.git("init", "-q")
        self.write("a.txt", "one\n")
        self.write("src/b.txt", "one\n")
        self.write(".gitignore", "target/\n*.log\n")
        self.git("add", "-A")
        self.git("commit", "-qm", "First")
        self.git("worktree", "add", "-q", "-b", "tree", self.tree)
        self.process, self.client, _ = space["start"]()
        self.at, self.told, self.took, self.kept = 0, [], [], {}

    def git(self, *arguments, folder=None):
        subprocess.run(["git", "-C", folder or self.work, *arguments], env=self.environment, check=True, capture_output=True)

    def write(self, path, text, folder=None):
        path = os.path.join(folder or self.work, path)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w") as file:
            file.write(text)

    def send(self, call, **more):
        self.at += 1
        self.client.send({"id": self.at, "call": call, **more})
        return self.at

    def answer(self, id, longest):
        """What the answer to this request is, or None. Nothing can be written while a read waits, so it looks first."""
        until, there = time.perf_counter() + longest, ctypes.c_ulong(0)
        handle = ctypes.c_void_p(msvcrt.get_osfhandle(self.client.pipe.fileno()))
        while id not in self.kept:
            if not ctypes.windll.kernel32.PeekNamedPipe(handle, None, 0, None, ctypes.byref(there), None):
                raise RuntimeError(self.name + " hung up")
            if not there.value:
                if time.perf_counter() > until:
                    return None
                time.sleep(0.002)
                continue
            message = self.client.next()
            if "id" in message:
                self.kept[message["id"]] = message
        return self.kept[id]

    def tell(self, what, id, longest):
        answer = self.answer(id, longest)
        if answer is None:
            said = "nothing"
        elif "err" in answer:
            said = "refused, %s" % answer["err"].get("reason", answer["err"].get("kind"))
        else:
            said = answer["ok"].get("reply", str(answer["ok"]))
        self.told.append("%s: %s" % (what, said))

    def comes(self, what, act, id=None, thread=T):
        """Does it, and expects to hear of it."""
        id = id or self.send("stirred", thread=thread)
        # So that it is watched already.
        time.sleep(0.5)
        act()
        began = time.perf_counter()
        self.tell(what, id, LONGEST)
        self.took.append((time.perf_counter() - began) * 1000)
        # The rest of the same change may come a little later, and is no answer to the next one.
        while self.answer(id := self.send("stirred", thread=thread), QUIET) is not None:
            pass
        return id

    def run(self, at, **body):
        self.answer(self.send("run", command=number(9, at), body=body), LONGEST)


def many(d, folder):
    for at in range(300):
        d.write("%s/%d.txt" % (folder, at), "x")


def story(d):
    for at, (id, folder) in enumerate([(T, d.work), (PLAIN, d.plain), (TREE, d.tree), (GONE, d.root + "\\none")]):
        d.run(at, command="create_thread", id=id, account="claude", workdir=folder)
    d.tell("nobody knows the thread", d.send("stirred", thread=number(2, 9)), LONGEST)
    d.tell("its folder is not there", d.send("stirred", thread=GONE), LONGEST)
    waits = d.comes("a file is written", lambda: d.write("a.txt", "two\n"))
    d.write("target/built.bin", "x")
    d.write("run.log", "x")
    d.tell("files that Git ignores", waits, QUIET)
    many(d, "target/many")
    d.tell("many files that Git ignores", waits, QUIET)
    waits = d.comes("many files", lambda: many(d, "new"), waits)
    waits = d.comes("a file is renamed", lambda: os.rename(os.path.join(d.work, "src", "b.txt"), os.path.join(d.work, "src", "\u00fc c.txt")), waits)
    waits = d.comes("a folder goes", lambda: shutil.rmtree(os.path.join(d.work, "new")), waits)
    waits = d.comes("something is staged", lambda: d.git("add", "-A"), waits)
    waits = d.comes("a commit", lambda: d.git("commit", "-qm", "Second"), waits)
    waits = d.comes("another branch", lambda: d.git("switch", "-qc", "other"), waits)
    # What a window asks about the folder may not look like a change of it, or it would ask for ever.
    d.write("a.txt", "three\n")
    d.answer(waits, LONGEST)
    while d.answer(waits := d.send("stirred", thread=T), QUIET) is not None:
        pass
    for call in ("changes", "compared", "outgoing", "uncommitted", "files"):
        d.answer(d.send(call, thread=T), LONGEST)
    d.tell("somebody looks", waits, QUIET)
    # Whoever asks again is answered twice.
    second = d.send("stirred", thread=T)
    d.tell("asked again, the first", waits, LONGEST)
    d.tell("asked again, the second", second, QUIET)
    d.write("a.txt", "four\n")
    d.tell("asked again, after a change", second, LONGEST)
    d.write("a.txt", "five\n")
    time.sleep(1)
    d.tell("changed while nobody asked", d.send("stirred", thread=T), LONGEST)
    while d.answer(waits := d.send("stirred", thread=T), QUIET) is not None:
        pass
    # Another thread, and then another one.
    other = d.send("stirred", thread=PLAIN)
    d.tell("another thread, the first", waits, LONGEST)
    d.write("a.txt", "six\n")
    d.tell("another thread, a change in the first", other, QUIET)
    d.comes("a folder without Git", lambda: d.write("x.log", "x", d.plain), other, PLAIN)
    waits = d.comes("a file in a worktree", lambda: d.write("a.txt", "tree\n", d.tree), None, TREE)
    waits = d.comes("a commit in a worktree", lambda: d.git("commit", "-qam", "Third", folder=d.tree), waits, TREE)
    # Nothing holds on to a folder that is watched.
    shutil.rmtree(d.tree)
    d.tell("the folder goes", waits, LONGEST)
    d.tell("the folder is gone", d.send("stirred", thread=TREE), LONGEST)
    os.makedirs(d.tree)
    waits = d.send("stirred", thread=TREE)
    d.comes("the folder is there again", lambda: d.write("b.txt", "x", d.tree), waits, TREE)
    d.answer(d.send("shutdown"), LONGEST)
    d.process.wait(LONGEST)
    return d


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    with ThreadPoolExecutor(2) as pool:
        both = list(pool.map(lambda it: story(Daemon(*it)), [("rust", RUST), ("blood", BLOOD)]))
    for d in both:
        with open(os.path.join(ROOT, d.name + ".txt"), "w", encoding="utf-8") as file:
            file.write("\n".join(d.told))
    wrong = both[0].told != both[1].told
    for one, other in zip(both[0].told, both[1].told):
        if one != other:
            print("rust:  %s\nblood: %s" % (one, other))
    # Both could be wrong in the same way.
    quiet = {"files that Git ignores", "many files that Git ignores", "somebody looks", "asked again, the second", "another thread, a change in the first"}
    refused = {"nobody knows the thread", "its folder is not there", "the folder is gone"}
    for d in both:
        for it in d.told:
            what, said = it.split(": ", 1)
            if (said == "nothing") != (what in quiet) or said.startswith("refused") != (what in refused):
                print("%s, not as it should be: %s" % (d.name, it))
                wrong = True
    print("%d questions, answered after %s" % (len(both[0].told), " and ".join("%.0f ms in %s" % (statistics.median(d.took), d.name.capitalize()) for d in both)))
    sys.exit(wrong)
