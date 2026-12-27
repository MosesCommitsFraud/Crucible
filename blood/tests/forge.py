"""Asks both daemons about a repository on GitHub, and compares what they say, and what they asked `gh`.

    python forge.py <crucibled.exe in Rust> <crucibled.exe in Blood> <folder with stand_in.rs built as gh.exe and claude.exe> <folder of its own>

Windows only, needs Git, takes about a minute, and ends with 1 if something differs. `gh` is a stand-in, and Git may not
speak with any server. The folder must be empty or not there.
"""
import json
import os
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
turns = {"__name__": "turns", "__file__": os.path.join(HERE, "turns.py")}
exec(compile(open(turns["__file__"], encoding="utf-8").read(), "turns.py", "exec"), turns)
P, number, GIT = (turns[it] for it in ("P", "number", "GIT"))
ROOT = turns["base"]["ROOT"]
LONE, BARE, TAKEN = (number(1, at) for at in (2, 3, 4))
T, U, V = (number(2, at) for at in (1, 2, 3))


class Daemon(turns["Daemon"]):
    def __init__(self, name, program):
        super().__init__(name, program)
        self.top = os.path.dirname(self.data)
        self.asked = os.path.join(self.top, "asked")
        secrets = os.path.join(self.top, "secrets.json")
        with open(secrets, "w", encoding="utf-8") as file:
            json.dump({"my.1password.com": {"op://a/b/token": "tok-op"}}, file)
        self.space["ENVIRONMENT"].update(STAND_IN_OP=os.path.join(HERE, "op.py"), STAND_IN_SECRETS=secrets, STAND_IN_GH=os.path.join(HERE, "gh.py"), STAND_IN_ASKED=self.asked)
        with open(os.path.join(self.space["ENVIRONMENT"]["HOME"], ".gitconfig"), "a") as file:
            # Nothing may reach a real server.
            file.write('[protocol "https"]\n\tallow = never\n[protocol "http"]\n\tallow = never\n[protocol "ssh"]\n\tallow = never\n')
        self.heard, self.server = [], os.path.join(self.top, "server.git")
        subprocess.run([GIT, "init", "-q", "--bare", "-b", "main", self.server], check=True)
        self.git("remote", "add", "origin", "https://ada:hush@github.com/o/r.git")
        self.git("config", "remote.origin.pushurl", self.server)
        self.git("push", "-q", "origin", "main:main", "main:topic", "main:refs/pull/8/head")

    def folder_of(self, name, address=None):
        folder = os.path.join(self.top, name)
        self.git("clone", "-q", self.server, folder)
        self.git("-C", folder, "remote", "set-url", "origin", address or self.server)
        return folder

    def even(self, it, key=""):
        if isinstance(it, str):
            for folder in (self.top, os.path.realpath(self.top), os.path.normcase(self.top)):
                for one in (json.dumps(folder)[1:-1], folder, folder.replace("\\", "/")):
                    it = it.replace(one, "<top>")
            # Each has its own words for a text that is no JSON.
            it = it.replace("expected value at line 1 column 1", "this is no JSON")
        return super().even(it, key)

    def questions(self):
        """What `gh` was asked since the last time, in no order as some of it is asked at the same time."""
        if not os.path.exists(self.asked):
            return []
        with open(self.asked, encoding="utf-8") as file:
            found = [self.even(json.loads(it)) for it in file]
        os.remove(self.asked)
        for it in found:
            # The same whatever the order of the fields is.
            if it.get("input", "").startswith("{"):
                it["input"] = json.loads(it["input"])
            it["args"] = [arg[:60] if isinstance(arg, str) and arg.startswith("query=") and "fragment It" not in arg else arg for arg in it["args"]]
        found = [json.dumps(it, sort_keys=True, ensure_ascii=False) for it in found]
        # Whose token cannot be had is asked again for each step by one of them.
        return sorted({it for it in found if '"gone"' in it}) + sorted(it for it in found if '"gone"' not in it)

    def says(self, *all):
        with open(self.asked + ".says", "w", encoding="utf-8") as file:
            json.dump(all, file)

    def ask(self, call, without="", **more):
        self.at += 1
        self.client.send({"id": 100000 + self.at, "call": call, **more})
        while (answer := self.client.next()).get("id") != 100000 + self.at:
            pass
        answer.pop("id")
        text = json.dumps([call, more, without], ensure_ascii=False)
        if call in ("pull_detail", "take_pull") and "ok" not in answer:
            # One gives up what it still asks then, which may be written down a little later.
            time.sleep(1)
        questions = self.questions()
        self.heard.append((self.even(text), self.even(answer)))
        # What one asks at the same time, the other asks only after a good answer. And one asks for less.
        if "ok" in answer and call != "take_pull":
            self.heard.append(("asked", questions))
        return answer


def story(d):
    d.begin()
    ask = d.ask
    for id, name, root in ((P, "One", d.work), (LONE, "Lone", d.folder_of("lone", "https://github.com/o/lone.git")), (BARE, "Bare", os.path.join(d.top, "bare")), (TAKEN, "Taken", d.folder_of("taken"))):
        os.makedirs(root, exist_ok=True)
        d.run(command="add_project", id=id, name=name, root=root)
        d.run(command="trust_project", project=id, trusted=id != LONE)
    for id, project, folder in ((T, P, d.work), (U, LONE, os.path.join(d.top, "lone")), (V, BARE, os.path.join(d.top, "bare"))):
        d.run(command="create_thread", id=id, project=project, account="claude", workdir=folder)
    pulls(d)
    queue(d)
    issues(d)
    others(d)
    threads(d)
    repositories(d)
    choices(d)
    services(d)
    without(d)
    d.end()


def pulls(d):
    ask = d.ask
    ask("pulls", project=P)
    ask("pulls", project=P, ended=True)
    ask("pulls", project=P, most=2)
    ask("pulls", project=P, most=2, search={"which": "closed", "role": "reviewer", "words": " csv ", "traits": {"draft": False, "review": "refused", "passing": True, "author": "me", "labels": [["good first issue", "bug"], ['say "no"']], "without": ["old"]}})
    ask("pulls", project=P, search={})
    ask("pulls", project=P, ended=True, search={"which": "ended", "began": True})
    ask("pulls", project=BARE)
    ask("pulls", project=number(1, 99))
    for at in (7, 8, 9, 10, 404):
        ask("pull_detail", project=P, number=at)
    d.says(["reviewThreads", 1, "", "no"], ["mergeStateStatus", 1, "", "no"], ["changedFiles", 1, "", "no"], ["comments?per_page", 0, json.dumps([
        {"user": {"login": "ana"}, "body": "Rename it", "path": "src/a.rs", "line": 12, "created_at": "2026-12-20T09:00:07Z"}, {"user": {"login": "ana"}, "body": "Gone", "path": "b", "line": None, "original_line": 3, "created_at": "2026-12-20T09:00:08Z"},
        {"user": {"login": "bob"}, "body": "No place"}]), ""])
    ask("pull_detail", "remarks and what one may do", project=P, number=7)
    for out, code, error in (("", 1, "To get started with GitHub CLI, please run:  gh auth login\n"), ("", 1, "none of the git remotes configured for this repository point to a known GitHub host."), ("", 1, " no network\n"), ("", 0, "")):
        d.says(["pr", code, out, error])
        ask("pulls", error, project=P)
        ask("pull", error, thread=T)
        ask("pull_diff", error, project=P, number=7)
    d.says()
    ask("pull_diff", project=P, number=7)
    ask("pull_diff", project=P, number=7, commit="beef")
    ask("pull_diff", project=P, number=7, commit="dead")
    for act in ({"Comment": {"body": "Hm @x"}}, {"Comment": {"body": " "}}, {"Comment": {"body": "refuse"}}, {"Close": {}}, {"Close": {"body": "No"}}, {"Reopen": {"body": "refuse"}}, "Ready", "Draft", {"Rename": {"title": " --body x "}}, {"Rename": {"title": "a\nb"}},
                {"Describe": {"body": "@why"}}, {"Reword": {"remark": "IC_1", "body": "@x"}}, {"Reword": {"remark": "PRRC_1", "body": "x"}}, {"Reword": {"remark": "X_1", "body": "x"}}, {"Reword": {"remark": "IC_bad", "body": "x"}},
                {"React": {"remark": "IC_1", "kind": "Eyes", "on": False}}, {"React": {"remark": "IC_1", "kind": "ThumbsUp", "on": True}}, {"Rerun": {"url": "https://github.com/o/r/actions/runs/5/job/61"}}, {"Rerun": {"url": "https://a.example/61"}},
                "DeleteBranch", "Revert", "AllowRuns", {"Seen": {"path": "a b", "seen": True}}, {"Seen": {"path": "a", "seen": False}}, {"Maintainers": {"may": False}}):
        ask("act_on_pull", project=P, number=7, act=act)
    d.says(["pr list --base", 0, "[{\"number\":1}]", ""])
    ask("act_on_pull", "others go into it", project=P, number=7, act="DeleteBranch")
    ask("act_on_pull", "the branch of a fork", project=P, number=8, act="DeleteBranch")
    ask("merge_on_page", "a branch that stays", project=P, number=7, head="c0ffee", act={"Merge": {"how": "Squash", "delete": True}})
    d.says()
    for act in ({"Merge": {"how": "Squash", "delete": True}}, {"Merge": {"how": "Rebase", "delete": False}}, {"Auto": "Merge"}, "StopAuto", "Update", "UpdateByRebase"):
        ask("merge_on_page", project=P, number=7, head="c0ffee", act=act)
    ask("merge_on_page", project=P, number=8, head="c0ffee", act={"Merge": {"how": "Squash", "delete": False}})
    ask("merge_on_page", project=P, number=7, head="", act={"Auto": "Merge"})
    ask("merge_on_page", project=P, number=404, head="c", act={"Auto": "Merge"})
    remarks = [{"path": "a.rs", "removed": False, "from": 3, "to": 3, "text": "one"}, {"path": "b.rs", "removed": True, "from": 4, "to": 6, "text": "more\n"}]
    ask("review_pull", project=P, number=7, head="c0ffee", verdict="RequestChanges", body="Please", remarks=remarks)
    ask("review_pull", project=P, number=7, head="c0ffee", verdict="Approve")
    ask("review_pull", project=P, number=7, head="c0ffee", verdict="Comment", body="refuse")
    ask("pull_options", project=P)
    for facet, name, on in (("Labels", "--repo=x", True), ("Reviewers", " ana ", False), ("Milestone", "v1", True), ("Milestone", "", False), ("Assignees", " ", True), ("Reviewers", "ana,bob", True), ("Labels", "refuse", True)):
        ask("edit_pull", project=P, number=7, edit={"facet": facet, "name": name, "on": on})
    for act in ({"Answer": "@done"}, "Settle", "Reopen"):
        ask("discuss", project=P, discussion="T1", act=act)
    ask("discuss", project=P, discussion="bad", act="Settle")
    for job in ("actions/runs/5/job/61", "actions/runs/5/job/62?pr=3", "actions/runs/5/job/63", "pull/3"):
        ask("check_log", project=P, url="https://github.com/o/r/" + job)
    ask("pull_artifacts", project=P, number=7, head="c0ffee", page=1)
    ask("pull_artifacts", project=P, number=7, head="", page=0)
    ask("pull_artifacts", project=P, number=7, head="x&y", page=0)
    ask("take_pull", project=TAKEN, number=7)
    ask("take_pull", project=TAKEN, number=7, switch=True)
    ask("take_pull", project=TAKEN, number=8, switch=True)
    ask("take_pull", project=TAKEN, number=404)
    ask("take_pull", project=BARE, number=7)
    ask("repository", project=TAKEN)
    d.heard.append(("branches", d.git("-C", os.path.join(d.top, "taken"), "for-each-ref", "--format=%(refname) %(upstream) %(tree)")))


def queue(d):
    """Pull requests that are merged one after another. The daemon asks for them by itself, so only what comes of it counts."""
    def tell(call, **more):
        d.at += 1
        d.client.send({"id": 100000 + d.at, "call": call, "project": P, **more})
        while (answer := d.client.next()).get("id") != 100000 + d.at:
            pass
        answer.pop("id")
        return answer

    def found(it, number):
        """The pull request in an answer."""
        if isinstance(it, dict):
            if it.get("number") == number and "head" in it:
                return it
            it = list(it.values())
        return next(filter(None, (found(one, number) for one in it)), None) if isinstance(it, list) else None

    def timeless(it):
        if isinstance(it, dict):
            return {key: timeless(one) for key, one in it.items() if key != "since"}
        return [timeless(one) for one in it] if isinstance(it, list) else it

    def rests():
        end = time.time() + 60
        while True:
            answer = tell("merge_queue")
            text = json.dumps(answer)
            pulls = [it for it in answer["ok"]["pulls"] if it["step"] != "merged"]
            if not pulls or pulls[0]["step"] == "stopped":
                return answer
            assert time.time() < end, text
            time.sleep(0.2)

    def act(act):
        answer = tell("act_on_queue", act=act)
        text = json.dumps(act, ensure_ascii=False)
        if "ok" not in answer:
            d.heard.append((d.even(text), d.even(answer)))
        d.heard.append((d.even(text), d.even(timeless(rests()))))

    known = {number: found(tell("pull_detail", number=number), number) for number in (7, 8, 10, 11)}
    add = lambda number, how="Squash": act({"add": {"pull": known[number], "how": how, "commits": 1}})
    for number in (8, 10, 7, 7):
        add(number)
    add(11, "Merge")
    for it in ({"move": {"number": 11, "to": 0}}, {"retry": {"number": 7, "head": "c0ffee"}}, {"retry": {"number": 7, "head": "01d"}}, {"fresh": {"on": True}}, {"move": {"number": 7, "to": 0}},
               {"remove": {"number": 404}}, {"retry": {"number": 404, "head": "c"}}, "clear"):
        act(it)
    with open(os.path.join(d.data, "merging.json"), encoding="utf-8") as file:
        d.heard.append(("merging.json", d.even(timeless(json.load(file)))))
    act({"remove": {"number": 7}})
    d.questions()


def issues(d):
    ask = d.ask
    ask("issues", project=P)
    ask("issues", project=P, closed=True, search="label:bug", most=2)
    ask("issues", project=P, query={"role": "mentioned", "words": " csv ", "labels": ["good first issue", "bug"], "closed": False})
    ask("issues", project=P, query={"assignee": "@me", "newest": True})
    ask("issues", project=P, query={"assignee": "ben"})
    ask("issue_detail", project=P, number=3)
    ask("issue_detail", project=P, number=5)
    d.says(["graphql", 1, "", "no"], ["issues/3", 1, "", "no"])
    ask("issue_detail", "all but itself", project=P, number=3)
    ask("issues", "pinned ones", project=P)
    d.says()
    ask("issue_templates", project=P)
    d.write(".github/ISSUE_TEMPLATE/bug.md", "---\nname: Bug report\nabout: \"Something: broken\"\ntitle: '[Bug] '\nlabels: bug, 'needs help'\nassignees: ''\n---\n\n## Steps\n")
    d.write(".github/ISSUE_TEMPLATE/a form.yml", "name: Form\n")
    d.write(".github/ISSUE_TEMPLATE/Plain.MD", "\ufeffJust text\n")
    d.write(".gitlab/issue_templates/Else.md", "---\nname:\nassignees: [a, \"b c\"]\n---\r\nBody\r\n")
    ask("issue_templates", project=P)
    ask("create_issue", project=P, title=" New ", body="@b", labels=["bug", "a b"], assignees=["ana"])
    ask("create_issue", project=P, title=" ")
    for act in ({"act": "comment", "body": "Hm"}, {"act": "comment", "body": ""}, {"act": "close"}, {"act": "close", "not_planned": True}, {"act": "close", "duplicate": True}, {"act": "reopen"}, {"act": "rename", "title": " x "}, {"act": "rename", "title": " "},
                {"act": "describe", "body": "refuse"}, {"act": "react", "remark": "IC_1", "kind": "Heart", "on": True}, {"act": "give", "change": {"facet": "Labels", "name": "bug", "on": True}}, {"act": "give", "change": {"facet": "Milestone", "name": "v1", "on": True}}):
        ask("act_on_issue", project=P, number=3, act=act)


def others(d):
    ask = d.ask
    ask("releases", project=P)
    for tag in (" v1 ", "-v", "a b"):
        ask("release_detail", project=P, tag=tag)
    ask("save_release", project=P, release={"tag": "v3", "name": "Three", "body": "@n", "draft": True, "prerelease": False, "target": " main "})
    ask("save_release", project=P, was="v2", release={"tag": "v3"})
    ask("save_release", project=P, was="-v2", release={"tag": "v3"})
    ask("save_release", project=P, release={"tag": "v3", "name": "refuse"})
    ask("delete_release", project=P, tag="v1")
    ask("delete_release", project=P, tag="")
    ask("runs", project=P)
    ask("run_detail", project=P, run=1)
    for act in ("RerunFailed", "Rerun", "Cancel"):
        ask("act_on_run", project=P, run=1, act=act)
    ask("github_year")
    ask("inbox")
    ask("inbox", all=True, participating=True)
    for act in ("read", "done", "unsubscribe"):
        ask("act_on_notice", notice="12", act=act)
    ask("act_on_notice", notice="1/2", act="read")


def threads(d):
    ask = d.ask
    ask("pull", thread=T)
    ask("pull", thread=U)
    ask("pull", thread=V)
    ask("pull", thread=number(2, 99))
    ask("outgoing", thread=T)
    ask("outgoing", thread=T)
    ask("open_pull", thread=T, title=" ")
    ask("open_pull", thread=T, title="It", body="Co-authored-by: Claude <noreply@anthropic.com>")
    ask("open_pull", "there is nothing beyond", thread=T, title="It")
    d.git("switch", "-qc", "topic")
    d.write("new.txt", "new\n")
    ask("commit_part", thread=T, message="New", paths=["new.txt"])
    # What a hook does meanwhile. It says nothing about the time, since that is another one each time.
    d.write(".git/hooks/pre-commit", "#!/bin/sh\necho 'begins' >&2\ngit status >/dev/null\nprintf '\\033[1mchecking\\tit\\033[0m\\n' >&2\nsleep 3\n")
    d.write("more.txt", "more\n")
    other = d.space["Client"]()
    d.client.send({"id": 1, "call": "commit_part", "thread": T, "message": "More", "paths": ["more.txt"]})
    time.sleep(1.8)
    other.send({"id": 1, "call": "underway", "thread": T})
    found = other.next()
    if found["ok"].get("underway", {}).get("hook"):
        found["ok"]["underway"]["hook"][1] = "a time"
    d.heard.append(("underway", found["ok"]))
    while (answer := d.client.next()).get("id") != 1:
        pass
    d.heard.append(("committed", "ok" in answer))
    os.remove(os.path.join(d.work, ".git/hooks/pre-commit"))
    d.questions()
    ask("open_pull", thread=T, title=" It ", body=" Why ", draft=True)
    ask("open_pull", thread=T, title="refuse")
    ask("open_pull", thread=U, title="It")
    for thread in (T, U):
        ask("ready_pull", thread=thread, number=7)
        ask("merge_pull", thread=thread, number=7, head="c0ffee", how="Squash")
    ask("merge_pull", thread=T, number=8, head="c0ffee", how="Merge")
    ask("merge_pull", thread=T, number=7, head="", how="Merge")
    ask("underway", thread=T)
    d.git("switch", "-q", "main")


def repositories(d):
    ask = d.ask
    ask("project_folders", project=P)
    inner = os.path.join(d.work, "packages", "one")
    for name, folder in (("app", os.path.join(d.work, "app")), ("one", inner), ("docs", os.path.join(d.top, "docs"))):
        d.git("init", "-qb", "main", folder)
        d.git("-C", folder, "remote", "add", "origin", "https://ada:hush@github.com/o/%s.git" % name)
    for folder in ("node_modules/lib/.git", ".cache/.git", "plain/src", "packages/deep/two/.git"):
        os.makedirs(os.path.join(d.work, folder))
    d.write("linked/.git", "gitdir: elsewhere")
    d.write("all.code-workspace", '// Mine\n{ "folders": [ { "path": "." }, { "path": "app" }, { "path": "../docs", /* a name */ "name": "Docs, all" }, { "path": "../gone" }, { "path": ".." }, { "path": %s, "name": "Whole" }, ], }' % json.dumps(os.path.join(d.work, "linked")))
    ask("project_folders", project=P)
    ask("project_folders", project=P, addresses=True)
    d.run(command="track_folders", project=P, folders=[{"path": os.path.join(d.top, "docs"), "name": "docs"}, {"path": os.path.join(d.top, "gone"), "name": "gone"}])
    ask("project_folders", project=P, addresses=True)
    docs = os.path.join(d.top, "docs")
    for repository in (docs, inner, os.path.join(d.work, "plain"), os.path.join(d.top, "lone")):
        ask("within", repository=repository, ask={"call": "outgoing", "thread": T})
        ask("within", repository=repository, ask={"call": "pull", "thread": T})
    d.write("../docs/a.txt", "a\n")
    ask("within", repository=docs, ask={"call": "uncommitted", "thread": T})
    ask("within", repository=docs, ask={"call": "commit", "thread": T, "message": "First"})
    ask("within", repository=docs, ask={"call": "changes", "thread": T, "span": {"kind": "uncommitted"}})
    ask("within", repository=docs, ask={"call": "changes", "thread": T, "span": {"kind": "turn", "turn": number(3, 1)}})
    ask("within", repository=docs, ask={"call": "files", "thread": T})
    ask("within", repository=docs, ask={"call": "within", "repository": docs, "ask": {"call": "pull", "thread": T}})
    github = {"kind": "github", "name": "github.com"}
    for name in ("none", " /x", "o/refuse"):
        ask("publish", thread=V, publish={"host": github, "repository": name, "private": True, "remote": "origin"})
    bare = os.path.join(d.top, "bare")
    d.git("init", "-qb", "main", bare)
    ask("publish", "no commit", thread=V, publish={"host": github, "repository": "o/bare", "private": True, "remote": "origin"})
    ask("publish", "the same again", thread=V, publish={"host": github, "repository": "o/bare", "private": False, "remote": "origin"})
    ask("publish", "with ssh", thread=V, publish={"host": github, "repository": "o/bare", "private": False, "remote": "origin", "ssh": True})
    ask("publish_project", project=BARE, publish={"host": github, "repository": "o/else", "private": False, "remote": "-x"})
    d.heard.append(("remotes", d.git("-C", bare, "remote", "-v")))
    ask("publish", "with a push that fails", thread=T, publish={"host": github, "repository": "o/two", "private": False, "remote": "two"})


def choices(d):
    """As whom `gh` asks."""
    ask = d.ask
    for host in ({"account": "ana"}, {"account": "ana", "owners": {"o": "ben"}}, {"account": "ana", "repositories": {"o/r": "gone"}}, {"off": True}):
        d.run(command="set_repos", repos={"hosts": {"github.com": host}, "strip": False})
        ask("runs", str(host), project=P)
        ask("pull", str(host), thread=T)
        ask("act_on_run", str(host), project=P, run=1, act="Rerun")
        ask("act_on_pull", str(host), project=P, number=7, act="Ready")
        ask("merge_on_page", str(host), project=P, number=7, head="c0ffee", act={"Merge": {"how": "Squash", "delete": False}})
        ask("inbox", str(host))
    d.run(command="set_repos", repos={})


def services(d):
    """Who is signed in where, and the user's own tokens."""
    ask = d.ask
    ask("hosts")
    ask("services")
    ask("secret_stores", change={"Keep": {"id": "", "name": "Work", "account": "my.1password.com"}})
    secret = {"store": "work", "path": "op://a/b/token"}
    for key in ({"host": " https://GitHub.com/ ", "token": " tok-eve\n"}, {"site": "work.ghe.com", "token": "tok-ana-w"}, {"host": "git.work.org", "token": "tok-ben"}, {"host": "github.com", "token": "bad"},
                {"host": "github.com/x", "token": "tok-x"}, {"host": "github.com", "token": "a b"}, {"host": "github.com"}, {"host": "git.work.org", "token_from": {**secret, "path": "op://a/b/gone"}}, {"host": "git.work.org", "token_from": secret}):
        ask("sign_in_to", key=key)
    ask("hosts", "with tokens")
    ask("runs", "with a token", project=P)
    d.git("remote", "set-url", "origin", "git@git.work.org:team/it.git")
    ask("runs", "with a token from elsewhere", project=P)
    ask("sign_out_of", host="github.com")
    d.end()
    d.begin()
    ask("runs", "after a restart", project=P)
    ask("services", "after a restart")
    with open(os.path.join(d.data, "services.json"), encoding="utf-8") as file:
        d.heard.append(("services.json", json.load(file)))
    ask("secret_stores", change={"Remove": "work"})
    ask("services", "without the secrets")
    d.git("remote", "set-url", "origin", "https://ada:hush@github.com/o/r.git")
    d.run(command="set_repos", repos={"hosts": {"github.com": {"off": True}}, "strip": False})
    ask("hosts", "with one that is off")
    d.run(command="set_repos", repos={})


def without(d):
    """The same where there is no `gh`."""
    d.end()
    path = d.space["ENVIRONMENT"]["PATH"].split(";")
    d.space["ENVIRONMENT"]["PATH"] = ";".join(it for it in path if it != turns["base"]["STAND_IN"])
    d.begin()
    for call, more in (("pulls", {}), ("issues", {}), ("runs", {}), ("releases", {}), ("pull_detail", {"number": 7}), ("check_log", {"url": "https://github.com/o/r/actions/runs/5/job/61"}), ("act_on_run", {"run": 1, "act": "Rerun"}), ("act_on_pull", {"number": 7, "act": "Ready"})):
        d.ask(call, "gh", project=P, **more)
    d.ask("pull", "gh", thread=T)
    d.ask("inbox", "gh")
    d.ask("github_year", "gh")


def main():
    if os.path.exists(ROOT) and os.listdir(ROOT):
        sys.exit("%s is not empty" % ROOT)
    wrong, told = [], []
    for name, program in (("rust", turns["base"]["RUST"]), ("blood", turns["base"]["BLOOD"])):
        d = Daemon(name, program)
        try:
            story(d)
        except Exception as error:
            wrong.append("%s: %s: %s" % (name, type(error).__name__, error))
            d.process.kill()
        it = [json.dumps([what, answer], ensure_ascii=False, sort_keys=True) for what, answer in [(d.even(what), answer) for what, answer in d.said] + d.heard]
        told.append(it)
        with open(os.path.join(ROOT, name + ".txt"), "w", encoding="utf-8") as file:
            file.write("\n".join(it) + "\n")
    differs = [at for at, (one, other) in enumerate(zip(*told)) if one != other]
    print("\n".join(wrong) or "both told the whole story")
    print("%d and %d things were said, %s" % (len(told[0]), len(told[1]), "%d differ, first %d" % (len(differs), differs[0]) if differs else "all the same"))
    sys.exit(1 if wrong or differs or len(told[0]) != len(told[1]) else 0)


if __name__ == "__main__":
    main()
