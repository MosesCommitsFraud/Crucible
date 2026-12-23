"""Lets a stand-in for Claude Code change files under both daemons, and compares what they kept of each turn.

    python turns.py <crucibled.exe in Rust> <crucibled.exe in Blood> <folder with stand_in.rs built as claude.exe> <folder of its own>

Windows only, needs Git, takes about half a minute, and ends with 1 if something differs. Nothing is ever sent to a
model. The folder must be empty or not there.
"""
import concurrent.futures
import json
import os
import re
import shutil
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
base = {"__name__": "agent", "__file__": os.path.join(HERE, "agent.py")}
exec(compile(open(base["__file__"], encoding="utf-8").read(), "agent.py", "exec"), base)
P, number = base["P"], base["number"]
T, SECOND, BOLD = (number(2, at) for at in (1, 2, 3))
DATE = "2026-01-02T03:04:05+0100"


def git_folder():
    """The one that Git for Windows is found in by other programs, also if this runs in its own shell."""
    folder = os.path.dirname(shutil.which("git"))
    usual = os.path.normpath(os.path.join(folder, "..", "..", "cmd"))
    return usual if os.path.exists(os.path.join(usual, "git.exe")) else folder


GIT = os.path.join(git_folder(), "git.exe")


class Daemon(base["Daemon"]):
    def __init__(self, name, program):
        super().__init__(name, program)
        environment = self.space["ENVIRONMENT"]
        environment["PATH"] = os.path.dirname(GIT) + ";" + environment["PATH"]
        environment.update(GIT_AUTHOR_DATE=DATE, GIT_COMMITTER_DATE=DATE, GIT_CONFIG_NOSYSTEM="1")
        with open(os.path.join(environment["HOME"], ".gitconfig"), "w") as file:
            file.write("[user]\n\tname = Ada\n\temail = ada@example.com\n[core]\n\tautocrlf = false\n")
        self.git("init", "-qb", "main")
        for name, text in ((".gitignore", "arguments\n*.log\n"), ("seed.txt", "one\ntwo\nthree\n"), ("src/deep.txt", "deep\n")):
            self.write(name, text)
        self.git("add", "-A")
        self.git("commit", "-qm", "Begin")

    def git(self, *arguments):
        done = subprocess.run([GIT, "-C", self.work, *arguments], env=self.space["ENVIRONMENT"], capture_output=True)
        if done.returncode:
            raise RuntimeError("git %s: %s" % (arguments, done.stderr))
        return done.stdout.decode().strip()

    def write(self, path, text):
        path = os.path.join(self.work, path)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "wb") as file:
            file.write(text.encode())

    def kept(self):
        """What is kept last comes a moment after the end of the turn."""
        found = None
        while found != (found := sorted(self.git("for-each-ref", "--format=%(refname) %(tree)", "refs/crucible").split("\n"))):
            time.sleep(0.4)
        return found

    def tell(self, call, **more):
        self.at += 1
        id = 100000 + self.at
        self.client.send({"id": id, "call": call, **more})
        while (answer := self.client.next()).get("id") != id:
            pass
        answer = {key: answer[key] for key in ("ok", "err") if key in answer}
        self.said.append(("%s %s" % (call, json.dumps(self.even(more))), answer))
        return answer.get("ok", {})

    def even(self, it, key=""):
        if key == "at" and isinstance(it, int) or key == "seq":
            return "a time"
        return super().even(re.sub(r"/restored/\d+", "/restored/<at>", it) if isinstance(it, str) else it, key)


def story(d):
    d.begin()
    d.run(command="add_project", id=P, name="One", root=d.work)
    d.run(command="trust_project", project=P, trusted=True)
    for it in (T, SECOND):
        d.run(command="create_thread", id=it, project=P, account="claude", workdir=d.work)
    turns = []
    for text in ("write a.txt hello", "write seed.txt all is new", "remove src/deep.txt", "nothing"):
        d.send(T, text)
        turns.append(d.turns[T]["id"])
        d.tell("changes", thread=T, span={"kind": "turn", "turn": turns[-1]})
        d.tell("changes_since", thread=T, since={"kept": "before", "turn": turns[0]})
    d.write("mine.txt", "by hand\n")
    d.send(SECOND, "write b.txt second")
    d.tell("changes", thread=SECOND, span={"kind": "turn", "turn": d.turns[SECOND]["id"]})
    d.tell("changes", thread=T, span={"kind": "turn", "turn": turns[1]}, ignore_space=True)
    d.tell("restore", thread=T, to={"kept": "before", "turn": turns[1]})
    d.begins(T, "hang", "running")
    running = d.turns[T]["id"]
    d.write("while.txt", "while it works\n")
    d.tell("changes", thread=T, span={"kind": "turn", "turn": running})
    d.tell("discard", thread=SECOND, paths=["seed.txt"], since={"kept": "before", "turn": turns[0]})
    d.run(command="stop", thread=T)
    d.until(lambda: d.rests(T), "it stopped")
    d.tell("changes", thread=T, span={"kind": "turn", "turn": running})
    d.tell("discard", thread=T, paths=["seed.txt", "src/deep.txt", "a.txt"], since={"kept": "before", "turn": turns[0]})
    d.send(T, "say what you heard")
    d.send(SECOND, "say what you heard")
    d.send(SECOND, "and again")
    # An agent that is stopped before it heard anything.
    d.run(command="create_thread", id=BOLD, project=P, account="claude", workdir=d.work)
    d.run(command="send", thread=BOLD, text="hang")
    d.run(command="stop", thread=BOLD)
    d.until(lambda: d.rests(BOLD), "it stopped before it began")
    for it in (T, SECOND, BOLD):
        d.tell("conversation", thread=it)
    d.git("switch", "-qc", "other")
    d.send(T, "nothing")
    d.tell("changes", thread=T, span={"kind": "turn", "turn": d.turns[T]["id"]})
    d.until(lambda: d.threads[T].get("ran_on") == "other", "it is known where it worked")
    d.said.append(("the threads", [d.threads[it] for it in (T, SECOND, BOLD)]))
    # Whether that one was still kept depends on the time.
    d.said.append(("what was kept", [it for it in d.kept() if BOLD not in it]))
    d.said.append(("the files", d.git("status", "--porcelain=v2")))
    d.end()


def attempt(d):
    """What was said until something went wrong is worth a look too."""
    try:
        story(d)
    except Exception as error:
        print("%s: %r" % (d.name, error))
        d.process.kill()
        return 1
    return 0


def main():
    both = [Daemon("rust", RUST), Daemon("blood", BLOOD)]
    with concurrent.futures.ThreadPoolExecutor() as at_once:
        different = sum(at_once.map(attempt, both))
    rust, blood = ([(d.even(asked), d.even(it)) for asked, it in d.said] for d in both)
    for (asked, one), (_, other) in zip(rust, blood):
        if one != other:
            different += 1
            one, other = (json.dumps(it, sort_keys=True) for it in (one, other))
            at = next((at for at, (a, b) in enumerate(zip(one, other)) if a != b), min(len(one), len(other)))
            print("DIFFERENT", asked[:300])
            print("  rust: ", one[max(0, at - 150):at + 300])
            print("  blood:", other[max(0, at - 150):at + 300])
    print("%d answers, %s" % (len(rust), "%d different" % different if different else "all the same"))
    return 1 if different or len(rust) != len(blood) else 0


RUST, BLOOD = base["RUST"], base["BLOOD"]
if __name__ == "__main__":
    sys.exit(main())
