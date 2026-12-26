"""Asks the daemon in Rust and the one in Blood the same about the same repositories, and compares what they answer.

    python files.py <crucibled.exe in Rust> <crucibled.exe in Blood> <folder of its own>

Windows only, needs Git, takes about half a minute, and ends with 1 if something differs. The folder must be empty or not
there. Everything stays in it: the server that is pushed to is a folder too.
"""
import base64
import concurrent.futures
import json
import os
import re
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
RUST, BLOOD, ROOT = map(os.path.abspath, sys.argv[1:4])
DATE = "2026-01-02T03:04:05+0100"


def number(kind, at):
    return "01900000-0000-7000-8000-%04x%08x" % (kind, at)


P, PLAIN, EMPTY = (number(1, at) for at in (1, 2, 3))
T, BELOW, OUT, GONE, NEW, OUTER = (number(2, at) for at in (1, 2, 3, 4, 5, 6))


class Daemon:
    def __init__(self, name, program):
        self.name, self.root = name, os.path.join(ROOT, name)
        for part in ("data", "home", "work", "plain", "empty", "temp"):
            os.makedirs(os.path.join(self.root, part))
        self.work = os.path.join(self.root, "work")
        source = open(os.path.join(HERE, "boundary.py"), encoding="utf-8").read()
        space = {"__name__": "boundary"}
        argv, sys.argv = sys.argv, ["boundary.py", program, os.path.join(self.root, "data")]
        exec(compile(source, "boundary.py", "exec"), space)
        sys.argv = argv
        home = os.path.join(self.root, "home")
        with open(os.path.join(home, ".gitconfig"), "w") as file:
            file.write("[user]\n\tname = Ada\n\temail = ada@example.com\n[init]\n\tdefaultBranch = main\n[core]\n\tautocrlf = false\n")
            # What somebody may have set for themselves. The program for signatures says only that it knows no such option.
            file.write("[grep]\n\tcolumn = true\n[log]\n\tshowSignature = true\n[gpg]\n\tprogram = git\n")
        # Commits made at the same time by the same person have the same id.
        self.environment = dict(space["ENVIRONMENT"], HOME=home, USERPROFILE=home, TEMP=os.path.join(self.root, "temp"), TMP=os.path.join(self.root, "temp"),
                                GIT_AUTHOR_DATE=DATE, GIT_COMMITTER_DATE=DATE, GIT_CONFIG_NOSYSTEM="1")
        space["ENVIRONMENT"] = self.environment
        self.fill()
        self.process, self.client, _ = space["start"]()
        self.at, self.told, self.took = 0, [], {}

    def git(self, *arguments, folder=None):
        done = subprocess.run(["git", "-C", folder or self.work, *arguments], env=self.environment, capture_output=True)
        if done.returncode:
            raise RuntimeError("git %s: %s" % (arguments, done.stderr))
        return done.stdout.decode().strip()

    def write(self, path, data, folder=None):
        path = os.path.join(folder or self.work, path)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "wb") as file:
            file.write(data if isinstance(data, bytes) else data.encode())

    def fill(self):
        git, write = self.git, self.write
        server = os.path.join(self.root, "server.git")
        subprocess.run(["git", "init", "-q", "--bare", "-b", "main", server], env=self.environment, check=True)
        git("init", "-q")
        write(".gitignore", "target/\n*.log\n")
        write("a.txt", "one\ntwo\nthree\nfour\nfive\n")
        write("src/main.rs", "fn main() {\n    println!(\"hello\");\n}\n")
        write("Gr\u00f6\u00dfe \u4e2d.txt", "gro\u00df\n")
        write("bin.dat", bytes(range(256)) * 4)
        write("windows.txt", "a\r\nb\r\nc\r\n")
        write("deep/er/x.md", "# X\n")
        write("gone.txt", "will go\n")
        write("moves.txt", "".join("line %d\n" % at for at in range(30)))
        git("add", "-A")
        git("commit", "-qm", "First commit\n\nWith a body.")
        git("tag", "v1")
        write("a.txt", "one\ntwo\nthree and more\nfour\nfive\n")
        git("commit", "-qam", "Change a line \u00e4\u4e2d")
        git("switch", "-qc", "feature")
        write("feature.txt", "new\n")
        git("add", "-A")
        git("commit", "-qm", "A feature\n\nCo-Authored-By: Claude <noreply@anthropic.com>")
        git("switch", "-q", "main")
        write("src/lib.rs", "pub fn lib() {}\n")
        git("add", "-A")
        git("commit", "-qm", "Add lib")
        git("merge", "-q", "--no-ff", "-m", "Merge feature", "feature")
        git("remote", "add", "origin", server)
        git("push", "-qu", "origin", "main")
        git("push", "-q", "origin", "feature")
        # Somebody else pushes something.
        other = os.path.join(self.root, "other")
        subprocess.run(["git", "clone", "-q", server, other], env=self.environment, check=True)
        write("theirs.txt", "theirs\n", other)
        git("add", "-A", folder=other)
        git("commit", "-qm", "Theirs", folder=other)
        git("push", "-q", folder=other)
        write("ours.txt", "ours\n")
        git("add", "-A")
        git("commit", "-qm", "Ours")
        head, message = git("cat-file", "commit", "HEAD").split("\n\n", 1)
        write(".git/signed", "%s\ngpgsig -----BEGIN PGP SIGNATURE-----\n \n AAAA\n -----END PGP SIGNATURE-----\n\n%s\n" % (head, message))
        git("reset", "-q", "--soft", git("hash-object", "-t", "commit", "-w", ".git/signed"))
        git("remote", "set-head", "origin", "main")
        self.first = git("rev-parse", "v1")
        self.head = git("rev-parse", "HEAD")
        # What is not committed.
        write("a.txt", "zero\none\ntwo\nthree and more\nfour\nfive!\n")
        write("new \u00fc.txt", "new\nwithout an end")
        write("windows.txt", "a\r\nB\r\nc\r\n")
        os.remove(os.path.join(self.work, "gone.txt"))
        git("mv", "moves.txt", "moved.txt")
        write("target/built.bin", b"\0" * 100)
        write("run.log", "log\n")
        write("bin.dat", bytes(range(255, -1, -1)) * 4)
        write("large.txt", "0123456789abcde\n" * 400_000)
        write("some.txt", "text\n", os.path.join(self.root, "plain"))
        # Leads out of the project.
        subprocess.run(["cmd", "/c", "mklink", "/J", os.path.join(self.work, "target", "out"), os.path.join(self.root, "plain")], check=True, capture_output=True)

    def ask(self, call, **more):
        """What it answers, without its number."""
        self.at += 1
        began = time.perf_counter()
        self.client.send({"id": self.at, "call": call, **more})
        while (answer := self.client.next()).get("id") != self.at:
            pass
        self.took.setdefault(call, []).append((time.perf_counter() - began) * 1000)
        answer.pop("id")
        answer.pop("message", None)
        return answer

    def tell(self, call, **more):
        answer = self.ask(call, **more)
        self.told.append(("%s %s" % (call, json.dumps(self.even(more), ensure_ascii=True)), self.even(answer)))
        return answer.get("ok") or {}

    def even(self, it):
        if isinstance(it, dict):
            return {key: self.even(value) for key, value in it.items() if not (value is None or value is False or value == [])}
        if isinstance(it, list):
            return [self.even(value) for value in it]
        if isinstance(it, int) and it > 1_700_000_000_000:
            return "a time"
        if isinstance(it, str):
            # A time or a sum of what is in it, and each daemon has its own.
            it = re.sub(r"^\d+-[0-9a-f]{12,20}$", "a version", it)
            for way in (self.root, self.root.replace("\\", "/")):
                it = it.replace(way, "<root>")
            return it if len(it) < 3000 else it[:1500] + "..." + str(len(it)) + "..." + it[-1000:]
        return it

    def run(self, at, **body):
        self.tell("run", command=number(9, at), body=body)


def story(d):
    """Everything that is asked, in order."""
    there = os.path.join(d.root, "plain")
    d.run(1, command="add_project", id=P, name="One", root=d.work)
    d.run(2, command="add_project", id=PLAIN, name="Plain", root=there)
    d.run(3, command="add_project", id=EMPTY, name="Empty", root=os.path.join(d.root, "empty"))
    for at, (id, project, folder) in enumerate([(T, P, d.work), (BELOW, P, d.work + "\\src"), (OUT, PLAIN, there), (GONE, None, d.root + "\\none"), (NEW, EMPTY, d.root + "\\empty"), (OUTER, None, d.root + "\\outer")]):
        d.run(10 + at, command="create_thread", id=id, account="claude", workdir=folder, **({"project": project} if project else {}))
    look(d)
    save(d)
    change(d)
    parts(d)


def look(d):
    for project in (P, PLAIN, EMPTY, number(1, 9)):
        d.tell("repository", project=project)
        d.tell("tracking", project=project)
        d.tell("names", project=project)
        d.tell("history", project=project)
        d.tell("graph", project=project, lines=True)
        d.tell("steps", project=project)
        d.tell("project_files", project=project)
        d.tell("ignored_files", project=project)
    d.tell("tracking", project=P, fetch=True)
    for thread in (T, BELOW, OUT, GONE, NEW, number(2, 9)):
        d.tell("changes", thread=thread)
        d.tell("changes", thread=thread, span={"kind": "uncommitted"})
        d.tell("changes", thread=thread, span={"kind": "turn", "turn": number(3, 1)})
        d.tell("compared", thread=thread)
        d.tell("outgoing", thread=thread)
        d.tell("uncommitted", thread=thread)
        d.tell("files", thread=thread)
        d.tell("search", thread=thread, words="one")
        d.tell("changes_since", thread=thread, since={"kept": "before", "turn": number(3, 1)})
        d.tell("changes_since", thread=thread, since={"kept": "committed"})
    d.tell("changes", thread=T, ignore_space=True)
    for against in ("feature", "v1", "origin/main", "nothing", "--help"):
        d.tell("changes", thread=T, against=against)
        d.tell("compared", thread=T, against=against)
        d.tell("files_at", project=P, at=against)
    for commit in (d.first, d.head, "HEAD", "0" * 40, "v1", ""):
        d.tell("changes", thread=T, span={"kind": "commit", "id": commit})
        d.tell("commit_diff", project=P, commit=commit)
        d.tell("commit_diff", project=P, commit=commit, since=d.first)
        d.tell("file_at", project=P, commit=commit, path="a.txt")
        d.tell("file_at", project=P, commit=commit, path="bin.dat")
        d.tell("file_at", project=P, commit=commit, path="nothing")
    for file in ("a.txt", "src/main.rs", "Gr\u00f6\u00dfe \u4e2d.txt", "nothing", "../a", "bin.dat", "new \u00fc.txt", "windows.txt", "moved.txt"):
        d.tell("blame", project=P, file=file)
        d.tell("history", project=P, file=file)
        d.tell("take_file", project=P, path=file)
        d.tell("file", thread=T, path=file)
        d.tell("file_part", thread=T, path=file, **{"from": 3})
    for file in ("large.txt", "", ".", "src", ".git/HEAD", "C:\\Windows\\win.ini", "/etc", "a.txt:x", "src/../a.txt", "target/built.bin", "target/out", "target/out/some.txt", "target/out/none.txt", "../plain/some.txt", "../none.txt", "src/a:x"):
        d.tell("file", thread=T, path=file)
        d.tell("file_part", thread=T, path=file, **{"from": 0})
    for words, how in [("One", {}), ("One", {"case": True}), ("on", {"whole": True}), ("t[a-z]+e", {"pattern": True}), ("(", {"pattern": True}), ("(", {}), ("", {}),
                       ("\u00df", {}), ("three", {"whole": True, "case": True}), ("e", {}), ("-e", {}), ("\\", {}), ("0123", {})]:
        d.tell("search", thread=T, words=words, how={"case": False, "whole": False, "pattern": False, **how})
    d.tell("ignored_files", project=P, words="log")


def save(d):
    version = d.tell("file", thread=T, path="a.txt").get("version", "")
    d.tell("save_file", thread=T, path="a.txt", text="saved\n", version="wrong")
    saved = d.tell("save_file", thread=T, path="a.txt", text="saved\ntwo\n", version=version).get("version", "")
    d.tell("save_file", thread=T, path="a.txt", text="once more\n", version=version)
    d.tell("save_file", thread=T, path="a.txt", text="zero\none\ntwo\nthree and more\nfour\nfive!\n", version=saved)
    version = d.tell("file", thread=T, path="windows.txt").get("version", "")
    d.tell("save_file", thread=T, path="windows.txt", text="a\nB\nc\nd\n", version=version)
    d.tell("save_file", thread=T, path="../out.txt", text="x", version="")
    d.tell("create_file", thread=T, path="made/by/hand.txt")
    d.tell("create_file", thread=T, path="made/by/hand.txt")
    d.tell("create_file", thread=T, path="src/hand.txt")
    d.tell("create_file", thread=T, path="../out.txt")
    d.tell("create_file", thread=T, path="target/out/new.txt")
    d.tell("create_file", thread=T, path="")
    d.tell("move_file", thread=T, **{"from": "src/hand.txt", "to": "src/moved.txt"})
    d.tell("move_file", thread=T, **{"from": "src/hand.txt", "to": "src/moved.txt"})
    d.tell("move_file", thread=T, **{"from": "src/moved.txt", "to": "a.txt"})
    d.tell("move_file", thread=T, **{"from": "src/moved.txt", "to": "no/folder/x"})
    d.tell("move_file", thread=T, **{"from": "src/moved.txt", "to": "src/Moved.txt"})
    d.tell("place_file", project=P, path="placed/x.bin", data=base64.b64encode(bytes(range(200))).decode())
    d.tell("place_file", project=P, path="a.txt", data="")
    d.tell("take_file", project=P, path="placed/x.bin")
    d.told.append(("the files", d.even(files(d.work))))


def files(folder):
    found = {}
    for place, folders, names in os.walk(folder):
        if ".git" in folders:
            folders.remove(".git")
        for name in names:
            path = os.path.join(place, name)
            data = open(path, "rb").read()
            found[os.path.relpath(path, folder)] = data.decode("latin-1") if len(data) < 1000 else len(data)
    return dict(sorted(found.items()))


def change(d):
    d.tell("commit", thread=T, message="Not trusted")
    d.tell("discard", thread=T, paths=["a.txt"])
    d.run(20, command="trust_project", project=P, trusted=True)
    d.run(21, command="trust_project", project=EMPTY, trusted=True)
    d.tell("restore", thread=T, to={"kept": "before", "turn": number(3, 1)})
    d.tell("discard", thread=T, paths=["gone.txt"], since={"kept": "committed"})
    patch = d.ask("changes", thread=T, span={"kind": "uncommitted"})
    d.told.append(("changes before a section goes", d.even(patch)))
    section = {"old": 1, "new": 1, "removed": [], "added": ["zero"]}
    d.tell("discard", thread=T, paths=["a.txt", "b"], section=section, since={"kept": "committed"})
    d.tell("discard", thread=T, paths=["a.txt"], section={**section, "added": ["other"]}, since={"kept": "committed"})
    d.tell("discard", thread=T, paths=["a.txt"], section=section, since={"kept": "committed"})
    d.tell("changes", thread=T, span={"kind": "uncommitted"})
    before = d.ask("discard", thread=T, paths=["new \u00fc.txt", "moved.txt", "moves.txt"], since={"kept": "committed"})
    d.told.append(("discard more", d.even(before)))
    d.told.append(("the files", d.even(files(d.work))))
    d.tell("changes_since", thread=T, since=before.get("ok", {}).get("before", {"kept": "committed"}))
    d.tell("commit_part", thread=T, message="Only a", paths=["a.txt"])
    d.tell("commit_part", thread=T, message="Nothing there", paths=["nothing"])
    d.tell("commit_part", thread=T, message="", paths=["windows.txt"])
    d.tell("uncommitted", thread=T)
    d.tell("commit_part", thread=T, message="Apart: with a branch!", paths=["windows.txt"], apart=True)
    d.tell("repository", project=P)
    d.tell("push", thread=T)
    d.tell("outgoing", thread=T)
    d.tell("commit", thread=T, message="The rest\n\nWith words.\n")
    d.tell("commit", thread=T, message="Nothing left")
    # Only its case is another one.
    d.git("mv", "a.txt", "A.txt")
    d.tell("discard", thread=T, paths=["a.txt", "A.txt"], since={"kept": "committed"})
    d.told.append(("the files after that", d.even(files(d.work))))
    d.tell("switch", project=P, branch="nothing")
    d.tell("switch", project=P, branch="main")
    d.tell("catch_up", thread=T)
    d.tell("tracking", project=P)
    d.tell("push", thread=T)
    d.tell("switch", project=P, branch="made here", create=True)
    d.tell("switch", project=P, branch="made-here", create=True)
    d.tell("switch", project=P, branch="made-here", create=True)
    d.tell("sync", project=P)
    d.tell("switch", project=P, branch="origin/feature")
    d.tell("switch", project=P, branch="feature")
    d.tell("sync", project=P)
    d.tell("go_back", project=P, to=d.first)
    d.tell("go_back", project=P, to="nothing")
    d.tell("steps", project=P)
    d.tell("history", project=P)
    d.tell("graph", project=P)
    d.tell("graph", project=P, most=2, lines=True)
    d.tell("names", project=P)
    d.tell("init_repository", project=P)
    d.tell("init_repository", project=EMPTY)
    d.tell("repository", project=EMPTY)
    d.write("begin.txt", "begin\n", os.path.join(d.root, "empty"))
    d.tell("changes", thread=NEW)
    d.tell("outgoing", thread=NEW)
    d.tell("uncommitted", thread=NEW)
    d.tell("commit", thread=NEW, message="Begin")
    d.tell("push", thread=NEW)
    d.tell("history", project=EMPTY)
    d.told.append(("what git says", d.even([d.git("status", "--porcelain=v2", "--branch"), d.git("log", "--all", "--format=%H %D %an %ad %s %b")])))
    d.told.append(("what is left in the temporary folder", [it for it in os.listdir(os.path.join(d.root, "temp")) if "crucible" in it]))


def hear(d):
    try:
        story(d)
        d.client.ask("shutdown")
        d.process.wait(20)
    finally:
        if d.process.poll() is None:
            d.process.kill()
    return d


def parts(d):
    """A repository with others in it, one of them further inside."""
    outer = os.path.join(d.root, "outer")
    for name in ("innermost", "inner", "outer"):
        folder = os.path.join(d.root, name)
        os.makedirs(folder)
        d.git("init", "-q", folder=folder)
        d.write(name + ".txt", name + "\n", folder)
        for below, place in (("inner", "lib/in ner"), ("innermost", "most")):
            if (name, below) in (("outer", "inner"), ("inner", "innermost")):
                d.git("-c", "protocol.file.allow=always", "submodule", "add", "-q", "../" + below, place, folder=folder)
        d.git("add", "-A", folder=folder)
        d.git("commit", "-qm", "Begin " + name, folder=folder)
    d.git("-c", "protocol.file.allow=always", "submodule", "update", "-q", "--init", "--recursive", folder=outer)
    inner = os.path.join(outer, "lib", "in ner")
    d.git("switch", "-qc", "work", folder=inner)
    d.write("inner.txt", "changed\n", inner)
    d.write("new.txt", "new\n", inner)
    d.write("most/innermost.txt", "changed too\n", inner)
    d.write("outer.txt", "changed here\n", outer)
    for kind in ("all", "uncommitted"):
        d.tell("changes", thread=OUTER, span={"kind": kind})
    d.tell("uncommitted", thread=OUTER)
    d.tell("changes_since", thread=OUTER, since={"kept": "committed"})
    before = d.ask("discard", thread=OUTER, paths=["lib/in ner/inner.txt", "lib/in ner/most/innermost.txt"], since={"kept": "committed"})
    d.told.append(("discard inside", d.even(before)))
    d.told.append(("the files", d.even(files(outer))))
    d.tell("changes_since", thread=OUTER, since=before.get("ok", {}).get("before", {"kept": "committed"}))
    d.tell("commit_part", thread=OUTER, message="Inside", paths=["lib/in ner/new.txt"])
    d.tell("commit", thread=OUTER, message="All of it")
    d.tell("history", project=P)
    d.tell("graph", project=P)
    d.tell("graph", project=P, most=2, lines=True)
    d.told.append(("what git says", d.even([d.git("status", "--porcelain=v2", "--branch", folder=it) for it in (outer, inner)])))


def main():
    with concurrent.futures.ThreadPoolExecutor() as at_once:
        rust, blood = at_once.map(hear, [Daemon("rust", RUST), Daemon("blood", BLOOD)])
    different = 0
    for (asked, one), (also, other) in zip(rust.told, blood.told):
        assert asked == also, (asked, also)
        if one != other:
            different += 1
            print("DIFFERENT", asked[:300])
            print("  rust: ", shorten(one, other))
            print("  blood:", shorten(other, one))
    print("%d answers, %s" % (len(rust.told), "%d different" % different if different else "all the same"))
    for call in sorted(rust.took):
        middle = [sorted(d.took[call])[len(d.took[call]) // 2] for d in (rust, blood)]
        if max(middle) > 2:
            print("%-16s rust %6.1f ms, blood %6.1f ms" % (call, *middle))
    return 1 if different else 0


def shorten(it, other):
    """From shortly before the first difference on."""
    one, two = json.dumps(it, sort_keys=True), json.dumps(other, sort_keys=True)
    at = next((at for at, (a, b) in enumerate(zip(one, two)) if a != b), min(len(one), len(two)))
    return one[max(0, at - 100):at + 250]


if __name__ == "__main__":
    sys.exit(main())
