"""Lets the agents of both daemons work with pull requests and issues by Crucible's own tools, and compares what they and
the user hear, and what both asked `gh`.

    python forging.py <crucibled.exe in Rust> <crucibled.exe in Blood> <folder with stand_in.rs built as gh.exe and claude.exe> <folder of its own>

Windows only, needs Git, takes about a minute, and ends with 1 if something differs. `gh` is a stand-in, Git may not speak
with any server, and nothing is ever sent to a model.
"""
import json
import os
import re
import subprocess
import time

HERE = os.path.dirname(os.path.abspath(__file__))
together = {"__name__": "together", "__file__": os.path.join(HERE, "together.py")}
exec(compile(open(together["__file__"], encoding="utf-8").read(), "together.py", "exec"), together)
P, number, agent, GIT = (together[it] for it in ("P", "number", "agent", "GIT"))
READS = ("list_issues", "read_issue", "list_pull_requests", "read_pull_request", "read_check_log", "read_pull_request_guide", "link_pull_request", "link_issue")


class Daemon(together["Daemon"]):
    def __init__(self, name, program):
        super().__init__(name, program)
        self.top = os.path.dirname(self.data)
        self.asked_gh = os.path.join(self.top, "asked")
        self.space["ENVIRONMENT"].update(STAND_IN_GH=os.path.join(HERE, "gh.py"), STAND_IN_ASKED=self.asked_gh)
        with open(os.path.join(self.space["ENVIRONMENT"]["HOME"], ".gitconfig"), "a") as file:
            # Nothing may reach a real server.
            file.write('[protocol "https"]\n\tallow = never\n[protocol "http"]\n\tallow = never\n[protocol "ssh"]\n\tallow = never\n')
        server = os.path.join(self.top, "server.git")
        subprocess.run([GIT, "init", "-q", "--bare", "-b", "main", server], check=True)
        self.git("remote", "add", "origin", "https://github.com/o/r.git")
        self.git("config", "remote.origin.pushurl", server)
        self.git("push", "-q", "origin", "main:main")

    def git(self, *arguments):
        return subprocess.run([GIT, "-C", self.work, *arguments], env=self.space["ENVIRONMENT"], check=True, capture_output=True, text=True).stdout

    def note(self, what, answer):
        text = json.dumps(answer)
        for folder in (self.top, os.path.realpath(self.top)):
            text = text.replace(json.dumps(json.dumps(folder)[1:-1])[1:-1], "<top>").replace(json.dumps(folder)[1:-1], "<top>")
        super().note(what, json.loads(re.sub("x{99,}", "xxx…", text)))
        return answer

    def questions(self, what):
        """What `gh` was asked since the last time, in no order as some of it is asked at the same time."""
        found = []
        if os.path.exists(self.asked_gh):
            with open(self.asked_gh, encoding="utf-8") as file:
                found = [json.loads(it) for it in file]
            os.remove(self.asked_gh)
        for it in found:
            it["in"] = ""
            it.pop("GIT_DIR", None)
            it["args"] = [arg[:60] if arg.startswith("query=") else arg for arg in it["args"]]
            if it["input"].startswith("{"):
                it["input"] = json.loads(it["input"])
        if what == "open_pull_request":
            # Only one of them also asks what the user would be shown now, which no agent hears of.
            found = [it for it in found if it["args"][:2] == ["pr", "create"]]
        self.note("gh was asked for " + what, sorted(json.dumps(it, sort_keys=True) for it in found))

    def does(self, holder, tool, good=True, **arguments):
        """With the user's yes, if one is needed."""
        said = self.use(holder, tool, **arguments) if tool in READS or not good else self.yes(holder, tool, **arguments)
        # What one asks at the same time, the other asks only after a good answer.
        if not said["ok"]["failed"]:
            self.questions(tool)
            return
        if tool in ("read_pull_request", "link_pull_request"):
            # One gives up what it still asks then, which may be written down a little later.
            time.sleep(1)
        if os.path.exists(self.asked_gh):
            os.remove(self.asked_gh)


def reads(d, one, alone):
    for tool in (*READS, "unlink_issue"):
        d.use(one, tool)
        d.use(alone, tool, number=7)
    for more in ({}, {"state": "all", "labels": ["bug", " "], "assignee": " ana ", "search": " crash "}, {"state": "gone"}, {"limit": 2}, {"limit": 0}, {"limit": 900, "state": "closed"}):
        d.does(one, "list_issues", **more)
    for at in (3, 5):
        d.does(one, "read_issue", number=at)
    for more in ({}, {"ended": True}, {"search": " csv "}, {"limit": 1}):
        d.does(one, "list_pull_requests", **more)
    for at in (7, 8, 10, 404):
        d.does(one, "read_pull_request", number=at)
    for url in ("https://github.com/o/r/actions/runs/5/job/61", "https://github.com/o/r/actions/runs/5/job/63", "https://a.example/61", " "):
        d.does(one, "read_check_log", url=url)
    d.does(one, "read_pull_request_guide", number=7)
    stop = {"title": "First", "summary": "All", "attention": {"kind": "taste", "note": "Is it?"}, "excerpts": [{"path": "a", "from": 1, "to": 2}, {"path": "b", "from": 1, "to": 2, "removed": True, "caption": "gone"}],
            "files": [{"path": "c"}, {"path": "d", "note": "Same"}], "notes": [{"path": "a", "line": 1, "title": "Why", "body": "So"}], "questions": ["Why?"]}
    os.makedirs(os.path.join(d.data, "guides"), exist_ok=True)
    with open(os.path.join(d.data, "guides", "https_3a_2f_2fgithub.com_2fo_2fr_2fpull_2f7.json"), "w") as file:
        json.dump({"head": "beef", "at": 5, "stops": [stop, {"title": "Second"}]}, file)
    d.does(one, "read_pull_request_guide", number=7)


def links(d, one):
    for tool, at in (("link_pull_request", 7), ("link_pull_request", 404), ("link_issue", 3), ("link_issue", 5)):
        d.does(one, tool, number=at)
    linked = lambda: d.note("the links", [{**it, "at": 0} for it in d.threads[one].get("links", [])])
    d.until(lambda: len(d.threads[one].get("links", [])) == 2, "both are linked")
    linked()
    for tool, at in (("unlink_issue", 7), ("unlink_pull_request", 7)):
        d.use(one, tool, number=at)
    d.until(lambda: len(d.threads[one].get("links", [])) == 1, "one is linked")
    linked()


def opened(d, thread):
    """What a command of the agent opened is linked, and after each turn it is seen what became of it."""
    d.send(thread, "opens")
    d.until(lambda: d.threads[thread].get("links"), "it is linked")
    d.note("what it opened", [{**it, "at": 0} for it in d.threads[thread]["links"]])
    said = os.path.join(d.top, "asked.says")
    with open(said, "w") as file:
        json.dump([["pr view 7", 0, json.dumps({"number": 7, "title": "Done", "url": "https://github.com/o/r/pull/7", "state": "MERGED", "baseRefName": "main", "headRefName": "topic"}), ""]], file)
    d.send(thread, "Hello")
    d.until(lambda: d.threads[thread]["links"][0]["item"]["pull"]["state"] == "Merged", "it is merged")
    d.note("what became of it", [{**it, "at": 0} for it in d.threads[thread]["links"]])
    os.remove(said)
    if os.path.exists(d.asked_gh):
        os.remove(d.asked_gh)


def writes(d, one, child):
    bad = (("change_pull_request", {}), ("change_pull_request", {"number": 7}), ("change_pull_request", {"number": 7, "state": "gone"}), ("review_pull_request", {"number": 7}), ("review_pull_request", {"number": 7, "head": "c0ffee"}),
           ("review_pull_request", {"number": 7, "head": "c0ffee", "verdict": "comment"}), ("review_pull_request", {"number": 7, "head": "c0ffee", "verdict": "approve", "comments": [{"path": "a", "text": "x"}]}),
           ("review_pull_request", {"number": 7, "head": "c0ffee", "verdict": "approve", "comments": [{}] * 51}), ("merge_pull_request", {"number": 7}), ("merge_pull_request", {"number": 7, "head": "c0ffee", "how": "fast"}),
           ("rerun_check", {"number": 7}), ("create_issue", {"body": "x"}), ("change_issue", {"number": 3}), ("change_issue", {"number": 3, "state": "closed"}), ("comment", {}), ("comment", {"number": 3}), ("comment", {"number": 3, "settled": True}),
           ("open_pull_request", {"title": " "}))
    for tool, more in bad:
        d.does(one, tool, False, **more)
    d.no(one, "create_issue", title="No", body="x", why="Not now")
    good = (("change_pull_request", {"number": 7, "title": " New ", "body": "", "add_labels": ["bug"], "remove_labels": ["odd", ""], "reviewers": ["ben"], "state": "draft"}), ("change_pull_request", {"number": 7, "body": "x", "state": "open"}),
            ("change_pull_request", {"number": 7, "title": "x", "body": "refuse", "state": "ready"}), ("change_pull_request", {"number": 7, "title": "refuse"}), ("change_pull_request", {"number": 7, "state": "closed"}),
            ("review_pull_request", {"number": 7, "head": "c0ffee", "verdict": "request_changes", "body": " No ", "comments": [{"path": "a", "line": 9, "from": 7, "text": "Why?"}, {"path": "b", "line": 1, "from": 5, "removed": True, "text": "x"}]}),
            ("review_pull_request", {"number": 7, "head": "c0ffee", "verdict": "approve"}), ("review_pull_request", {"number": 7, "head": "c0ffee", "verdict": "comment", "body": "refuse"}),
            ("merge_pull_request", {"number": 7, "head": "c0ffee"}), ("merge_pull_request", {"number": 7, "head": "c0ffee", "how": "rebase", "auto": True}),
            ("rerun_check", {"number": 7, "url": "https://github.com/o/r/actions/runs/5/job/61"}), ("create_issue", {"title": " It ", "body": " Why ", "labels": ["bug"], "assignees": ["ana"]}), ("create_issue", {"title": "refuse", "body": "x"}),
            ("change_issue", {"number": 3, "title": "x", "body": "y", "add_labels": ["bug"], "remove_labels": ["odd"], "add_assignees": ["ana"], "remove_assignees": ["bob"], "state": "duplicate"}), ("change_issue", {"number": 3, "state": "open"}),
            ("change_issue", {"number": 3, "state": "not_planned"}), ("change_issue", {"number": 3, "title": "x", "body": "refuse"}), ("change_issue", {"number": 3, "title": "x"}),
            ("comment", {"number": 3, "body": " Hm "}), ("comment", {"number": 7, "body": "Hm", "pull_request": True}), ("comment", {"number": 7, "body": "Yes", "discussion": "T1"}), ("comment", {"number": 7, "discussion": "T1", "settled": True}),
            ("comment", {"number": 7, "body": "So", "discussion": "T1", "settled": False}))
    for tool, more in good:
        d.does(one, tool, **more)
    for more in ({}, {"on": True}, {"on": False}):
        d.use(one, "watch_pull_request", **more)
        d.note("it is watched", bool(d.threads[one].get("watching")))
    d.use(child, "watch_pull_request")


def opens(d, one):
    d.does(one, "open_pull_request", title="It", body="")
    d.does(one, "open_pull_request", title="It", body="Co-authored-by: Claude <noreply@anthropic.com>")
    d.git("switch", "-qc", "topic")
    with open(os.path.join(d.work, "new.txt"), "w") as file:
        file.write("new\n")
    d.git("add", "-A")
    d.git("commit", "-qm", "New")
    d.does(one, "open_pull_request", title=" It ", body=" Why ", draft=True)
    d.note("what is on the server", d.git("ls-remote", os.path.join(d.top, "server.git")).splitlines()[-1].split("\t")[1])
    d.does(one, "open_pull_request", title="refuse", body="x")


def guides(d, one):
    """None is written, for the commits of the stand-in are nowhere."""
    for more in ({}, {"numbers": []}, {"numbers": [7, "x"]}, {"numbers": list(range(1, 30))}, {"numbers": [7]}):
        d.use(one, "write_pull_request_guides", **more)
    d.ask("set_writing", writing={"guides": True})
    d.use(one, "write_pull_request_guides", numbers=[7, 404, 7, 8, 405, 406, 407])
    end = time.perf_counter() + 20
    while "is being written" in (said := d.ask("use_tool", token=d.token(one), name="read_pull_request_guide", arguments={"number": 7}))["ok"]["text"]:
        assert time.perf_counter() < end, "it still writes"
        time.sleep(0.1)
    d.note("it was not written", said["ok"]["text"].split("\n")[0].split(": ")[0])


def story(d):
    d.begin()
    d.run(command="add_project", id=P, name="One", root=d.work)
    d.run(command="trust_project", project=P, trusted=True)
    one, alone = d.new(1), number(2, 4)
    d.run(command="create_thread", id=alone, project=None, account="claude", workdir=d.folder(4))
    for it in (one, alone):
        d.send(it, "Hello")
        d.token(it)
    opened(d, d.new(7))
    d.lists(one, "of a thread")
    d.use(one, "create_issue", title="x", body="x")
    for it in ("forge-write", "agents"):
        d.ask("switch_tool_group", group=it, on=True)
    d.use(one, "create_issue", title="Nobody works", body="x")
    d.old = set(d.threads)
    d.use(one, "task_start", title="Look", task="tools")
    child = d.child()
    d.begins(one, "hang", "running")
    try:
        reads(d, one, alone)
        links(d, one)
        writes(d, one, child)
        guides(d, one)
        opens(d, one)
        d.run(command="stop", thread=one)
        d.until(lambda: d.state(one) != "running", "it stopped")
        d.end()
    finally:
        d.told, d.said = [], d.heard


agent["Daemon"] = Daemon
if __name__ == "__main__":
    agent["main"](story)
