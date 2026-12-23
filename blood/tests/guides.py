"""Has stand-ins for agents write guides through pull requests for both daemons, and compares them.

    python guides.py <crucibled.exe in Rust> <crucibled.exe in Blood> <folder with stand_in.rs built as claude.exe, codex.exe, gh.exe and op.exe> <folder of its own>

Windows only, needs Git, takes about half a minute, and ends with 1 if something differs. Nothing is ever sent to a model,
`gh` is a stand-in, and Git may not speak with any server. It needs gh.py and "write_guide", which the daemon in Blood has
once it asks the servers for pull requests.
"""
import json
import os
import re
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
writing = {"__name__": "writing", "__file__": os.path.join(HERE, "writing.py")}
exec(compile(open(writing["__file__"], encoding="utf-8").read(), "writing.py", "exec"), writing)
P, base, choices = writing["P"], writing["base"], writing["choices"]
GIT = base["GIT"]


class Daemon(writing["Daemon"]):
    def __init__(self, name, program):
        super().__init__(name, program)
        self.space["ENVIRONMENT"].update(STAND_IN_GH=os.path.join(HERE, "writing_gh.py"))
        with open(os.path.join(self.space["ENVIRONMENT"]["HOME"], ".gitconfig"), "a") as file:
            # Nothing may reach a real server.
            file.write('[protocol "https"]\n\tallow = never\n[protocol "http"]\n\tallow = never\n[protocol "ssh"]\n\tallow = never\n')
        self.server = os.path.join(os.path.dirname(self.data), "server.git")
        subprocess.run([GIT, "init", "-q", "--bare", "-b", "main", self.server], check=True)
        self.git("remote", "add", "origin", self.server)
        self.write("a.rs", "".join("line %d\n" % at for at in range(60)))
        self.write("b.rs", "one\ntwo\n")
        self.git("add", ".")
        self.git("commit", "-q", "-m", "before")
        self.git("push", "-q", "origin", "HEAD:main")

    def pull(self, text, to, **more):
        """A pull request that only the server has, under this name."""
        self.git("switch", "-q", "--detach", "origin/main")
        self.write("a.rs", "".join("line %d\n" % at for at in range(20)) + text + "".join("line %d\n" % at for at in range(25, 60)))
        self.write("new one.rs", text)
        self.git("rm", "-q", "b.rs")
        self.git("add", ".")
        self.git("commit", "-q", "-m", "it")
        self.git("push", "-q", "--force", "origin", "HEAD:" + to)
        head = self.git("rev-parse", "HEAD").strip()
        self.git("switch", "-q", "main")
        self.git("reflog", "expire", "--expire=now", "--all")
        self.git("gc", "-q", "--prune=now")
        self.says(headRefOid=head, **more)
        return head

    def says(self, **more):
        it = {"number": 7, "title": "Lay out", "url": "https://github.com/o/r/pull/7", "state": "OPEN", "baseRefName": "main", "headRefName": "topic", "body": "", **more}
        with open(self.notes + "-gh.says", "w", encoding="utf-8") as file:
            json.dump([["pr view", 0, json.dumps(it), ""]], file)

    def even(self, it, key=""):
        if isinstance(it, str):
            it = re.sub(r"guide-[0-9A-Za-z_-]+", "guide-X", it)
            it = re.sub(r"\b[0-9a-f]{40}\b", "commit", it)
            # Each has its own words for it.
            it = re.sub(r"(the answer is no guide): .*", r"\1", it)
        return super().even(it, key)

    def knows(self):
        """What there is once nobody writes any more."""
        end = time.perf_counter() + 20
        while (answer := self.tell("guide", url="https://github.com/o/r/pull/7")).get("run") and answer["run"]["state"] == "running":
            if time.perf_counter() > end:
                raise RuntimeError("it still writes")
            time.sleep(0.05)
        it = json.loads(json.dumps(answer))
        for part in (it["guide"], it["run"]):
            if part:
                part.update({name: 1 for name in ("at", "since") if name in part})
        time.sleep(0.6)
        work = os.path.join(self.data, "guides", "work")
        left = {"work": os.listdir(work) if os.path.exists(work) else [], "refs": self.git("for-each-ref", "refs/crucible"), "trees": len(self.git("worktree", "list").splitlines())}
        self.heard.append(("guide", self.even([it, self.asked(), left])))

    def writes(self):
        self.asks("write_guide", project=P, number=7)
        self.knows()


def stops(*all):
    return " {%s}" % json.dumps({"stops": all})


def excerpt(path, start, end, side="new", caption=""):
    return {"path": path, "side": side, "start": start, "end": end, "caption": caption}


def story(d):
    d.tell("check_accounts")
    d.run(command="add_project", id=P, name="One", root=d.work)
    d.asks("set_writing", writing={"guides": True, "guide_words": " Short. "})
    first = {"title": "First", "attention": {"kind": "taste", "note": "Is it?"}, "summary": "All", "excerpts": [excerpt("a.rs", 1, 60), excerpt("b.rs", 1, 9, "old", "gone")], "files": [], "notes": [{"path": "a.rs", "line": 21, "title": "Why", "body": ""}], "questions": ["Why?", ""]}
    d.pull("new\nnewer\n", "refs/heads/topic", body="It <b>adds</b>" + stops(first))
    d.writes()
    # The branch is gone, but the server still has the commits under the number.
    d.pull("newest\n", "refs/pull/7/head", body="Again" + stops({"title": "Second"}))
    d.git("push", "-q", "origin", ":topic")
    d.asks("set_writing", writing={"guides": True, "guide_writer": {"account": "codex", "model": "gpt-luna"}})
    d.writes()
    d.says(headRefOid="1" * 40, body="Gone")
    d.writes()
    d.says(headRefOid="", body="None")
    d.asks("write_guide", project=P, number=7)
    d.pull("bad\n", "refs/heads/topic", body='Bad {{"fail": "Quota"}}')
    d.writes()
    d.pull("odd\n", "refs/heads/topic", body='Odd {{"stops": 5}}')
    d.writes()
    d.pull("slow\n", "refs/heads/topic", body='Slow {{"stops": [], "wait_stops": 2}}')
    for _ in range(2):
        d.asks("write_guide", project=P, number=7)
    d.knows()
    d.says(baseRefName="gone", headRefOid="2" * 40)
    d.writes()


if __name__ == "__main__":
    writing.update(Daemon=Daemon, story=story)
    writing["main"]()
