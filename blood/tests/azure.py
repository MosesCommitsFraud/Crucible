"""Asks both daemons about a project on Azure DevOps, and compares what they say, and what they asked `az` and `curl`.

    python azure.py <crucibled.exe in Rust> <crucibled.exe in Blood> <folder with stand_in.rs built as curl.exe and claude.exe> <folder of its own>

Windows only, needs Git, takes about a minute, and ends with 1 if something differs. Both programs are stand-ins, and Git
may not speak with any server. The folder must be empty or not there.
"""
import json
import os
import shutil
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
forge = {"__name__": "forge", "__file__": os.path.join(HERE, "forge.py")}
exec(compile(open(forge["__file__"], encoding="utf-8").read(), "forge.py", "exec"), forge)
P, TAKEN, BARE, T, V, STAND_IN = (forge.get(it) or forge["turns"]["base"][it] for it in ("P", "TAKEN", "BARE", "T", "V", "STAND_IN"))
ADDRESS = "https://work@dev.azure.com/work/My%20Project/_git/app"
PAGE = "https://dev.azure.com/work/My%20Project/"


class Daemon(forge["Daemon"]):
    def __init__(self, name, program):
        # The one in Rust lets Windows look, which begins beside the program. The other begins in the folder of Windows,
        # which is one of ours for it.
        self.programs = os.path.join(forge["turns"]["base"]["ROOT"], name + "-programs")
        os.makedirs(self.programs)
        shutil.copy(os.path.join(STAND_IN, "curl.exe"), self.programs)
        shutil.copytree(self.programs, os.path.join(self.programs, "windows", "System32"))
        with open(os.path.join(self.programs, "az.cmd"), "w") as file:
            file.write('@"%STAND_IN_PYTHON%" "%STAND_IN_AZ%" %*\n')
        # The tools for agents have to lie beside the daemon.
        shutil.copy(os.path.join(os.path.dirname(forge["turns"]["base"]["RUST"]), "crucible.exe"), self.programs)
        super().__init__(name, shutil.copy(program, os.path.join(self.programs, "crucibled.exe")))
        environment = self.space["ENVIRONMENT"]
        script = os.path.join(HERE, "az.py")
        # Should the real one be found all the same, it asks a proxy that is not there.
        environment.update(STAND_IN_AZ=script, STAND_IN_CURL=script, PATH=self.programs + ";" + environment["PATH"], HTTPS_PROXY="http://127.0.0.1:9", HTTP_PROXY="http://127.0.0.1:9", ALL_PROXY="http://127.0.0.1:9")
        environment.pop("NO_PROXY", None)
        if name == "blood":
            environment.update({key: os.path.join(self.programs, "windows") for key in environment if key.upper() == "SYSTEMROOT"})
        self.git("remote", "set-url", "origin", ADDRESS)
        self.git("switch", "-qc", "theirs")
        commits = [self.git("rev-parse", "HEAD").strip()]
        for at in ("one", "two"):
            self.write(at + ".txt", at + "\n")
            self.git("add", "-A")
            self.git("commit", "-qm", at)
            commits.append(self.git("rev-parse", "HEAD").strip())
        self.git("push", "-q", self.server, "theirs:refs/pull/8/merge")
        self.git("switch", "-q", "main")
        environment["STAND_IN_COMMITS"] = " ".join(commits)

    def even(self, it, key=""):
        if isinstance(it, str):
            # One takes the number from the answer, which may have none.
            it = it.replace("/pullrequests/0/", "/pullrequests/7/")
        return super().even(it, key)


def story(d):
    d.begin()
    for id, name, root in ((P, "One", d.work), (BARE, "Bare", os.path.join(d.top, "bare")), (TAKEN, "Taken", d.folder_of("taken"))):
        os.makedirs(root, exist_ok=True)
        d.run(command="add_project", id=id, name=name, root=root)
        d.run(command="trust_project", project=id, trusted=True)
    for id, project, folder in ((T, P, d.work), (V, BARE, os.path.join(d.top, "bare"))):
        d.run(command="create_thread", id=id, project=project, account="claude", workdir=folder)
    pulls(d)
    issues(d)
    others(d)
    threads(d)
    hosts(d)
    troubles(d)
    d.end()


def pulls(d):
    ask = d.ask
    ask("pulls", project=P)
    ask("pulls", project=P, ended=True)
    ask("pulls", project=P, ended=True, most=120)
    ask("pulls", project=P, most=1)
    ask("pulls", project=P, search={"which": "merged", "role": "author", "words": "nothing has this"})
    ask("pulls", project=P, search={"which": "closed", "role": "reviewer"})
    ask("pulls", project=P, search={"words": " ä  #7"})
    for words in ('"lay out" #7', '"out lay"', '"why ü'):
        ask("pulls", project=P, search={"words": words})
    ask("pulls", project=P, search={"which": "open", "traits": {"author": "@ben", "draft": True}})
    ask("pulls", project=P, search={})
    for at in (7, 8, 9, 10, 404):
        ask("pull_detail", project=P, number=at)
    for part in ("/threads", "/commits", "/statuses", "policy/evaluations"):
        d.says([part, 403, '{"message":"TF: no"}', ""])
        ask("pull_detail", "without " + part, project=P, number=7)
    d.says()
    for at in (7, 8, 9, 10, 11, 404):
        ask("pull_diff", project=P, number=at)
    ask("pull_diff", project=P, number=7, commit="beef")
    for act in ({"Comment": {"body": "Hm @x"}}, {"Comment": {"body": " "}}, {"Comment": {"body": "refuse"}}, {"Close": {}}, {"Close": {"body": "No"}}, {"Reopen": {"body": "refuse"}}, "Ready", "Draft", {"Rename": {"title": " x "}}, {"Rename": {"title": " "}},
                {"Describe": {"body": ""}}, {"Reword": {"remark": "1", "body": "x"}}, {"React": {"remark": "1", "kind": "Eyes", "on": False}}, {"Rerun": {"url": "https://a.example/61"}}, "DeleteBranch", "Revert", "AllowRuns", {"Seen": {"path": "a b", "seen": True}}, {"Maintainers": {"may": False}}):
        ask("act_on_pull", project=P, number=7, act=act)
    acts = ({"Merge": {"how": "Squash", "delete": True}}, {"Merge": {"how": "Rebase", "delete": False}}, {"Auto": "Merge"}, "StopAuto", "Update", "UpdateByRebase")
    for act in acts:
        ask("merge_on_page", project=P, number=7, head="c0ffee", act=act)
        ask("merge_on_page", "without a head", project=P, number=7, head="", act=act)
    ask("merge_on_page", project=P, number=7, head="other", act=acts[0])
    d.run(command="set_repos", repos={"hosts": {}, "strip": False})
    ask("merge_on_page", "with all credits", project=P, number=7, head="c0ffee", act=acts[0])
    d.run(command="set_repos", repos={})
    remarks = [{"path": "a.rs", "removed": False, "from": 2, "to": 2, "text": "one"}, {"path": "a.rs", "removed": True, "from": 1, "to": 2, "text": "more\n"}]
    for verdict, more in (("RequestChanges", {"body": "Please", "remarks": remarks}), ("Approve", {}), ("Comment", {"body": "refuse"}), ("Comment", {"body": "x"})):
        ask("review_pull", project=P, number=7, head="c0ffee", verdict=verdict, **more)
    ask("review_pull", project=P, number=7, head="other", verdict="Approve")
    ask("pull_options", project=P)
    ask("suggest", project=P, what="People", words="")
    ask("release_notes", project=P, tag="v2", target="")
    for facet, name, on in (("Labels", "bug", True), ("Labels", "a b", False), ("Reviewers", " Ben ", True), ("Reviewers", "nobody", True), ("Reviewers", "Cleo", False), ("Reviewers", "nobody", False), ("Assignees", "Ben", True), ("Milestone", "v 2", True), ("Labels", " ", True)):
        ask("edit_pull", project=P, number=7, edit={"facet": facet, "name": name, "on": on})
    for id in ("7/1", "1", "7/x"):
        for act in ({"Answer": "@done"}, "Settle", "Reopen"):
            ask("discuss", project=P, discussion=id, act=act)
    for url in (PAGE + "_build/results?buildId=1&view=logs&j=j1", PAGE + "_build/results?buildId=1&view=logs&j=j3", PAGE + "_build/results?buildId=1", PAGE + "_build/results?buildId=3", PAGE + "_build/results?view=logs", PAGE + "_build/results?buildId=x", "https://ci.example.com/61"):
        ask("check_log", project=P, url=url)
    ask("pull_artifacts", project=P, number=7, head="c0ffee", page=1)


def issues(d):
    ask = d.ask
    ask("issues", project=P)
    ask("issues", project=P, closed=True, search=" it's ", most=2)
    ask("issues", project=P, query={"role": "mentioned"})
    ask("issues", project=P, query={"role": "author", "labels": ["bug", "ui"], "newest": True})
    ask("issues", project=P, query={"role": "assigned", "assignee": "Ben"})
    ask("issues", project=P, query={"assignee": "@me", "closed": False})
    ask("issues", project=P, query={"words": "none"})
    for most in (50, 120, 400):
        ask("issues", project=P, query={"words": "many"}, most=most)
    for at in (3, 4, 404):
        ask("issue_detail", project=P, number=at)
    d.says(["wit/workitems?ids", 500, "odd", ""])
    ask("issue_detail", "without the rest", project=P, number=3)
    d.says()
    ask("issue_templates", project=P)
    for more in ({"title": " New ", "body": "@b", "labels": ["bug", "a b"], "assignees": ["Anna", "Ben"]}, {"title": " "}, {"title": "Plain"}):
        ask("create_issue", project=P, **more)
    d.says(["workitemtypes", 200, '{"value":[{"name":"Epic"}]}', ""])
    ask("create_issue", "no kind", project=P, title="x")
    d.says()
    for act in ({"act": "comment", "body": "Hm"}, {"act": "comment", "body": ""}, {"act": "close"}, {"act": "close", "not_planned": True}, {"act": "reopen"}, {"act": "rename", "title": " x "}, {"act": "rename", "title": " "}, {"act": "describe", "body": "refuse"}, {"act": "describe", "body": "x"},
                {"act": "react", "remark": "1", "kind": "Heart", "on": True}, {"act": "give", "change": {"facet": "Labels", "name": "new", "on": True}}, {"act": "give", "change": {"facet": "Labels", "name": "bug", "on": False}}, {"act": "give", "change": {"facet": "Labels", "name": "a;b", "on": True}},
                {"act": "give", "change": {"facet": "Assignees", "name": "Ben", "on": False}}, {"act": "give", "change": {"facet": "Assignees", "name": "Dora", "on": False}}, {"act": "give", "change": {"facet": "Assignees", "name": "Dora", "on": True}}, {"act": "give", "change": {"facet": "Milestone", "name": "v1", "on": True}}):
        for at in (3, 4):
            ask("act_on_issue", project=P, number=at, act=act)
    ask("act_on_issue", project=P, number=5, act={"act": "close"})


def others(d):
    ask = d.ask
    ask("releases", project=P)
    ask("release_detail", project=P, tag="v2")
    ask("save_release", project=P, release={"tag": "v2", "name": "Two", "body": "News"})
    ask("delete_release", project=P, tag="v 1")
    ask("runs", project=P)
    for run in (1, 2, 404):
        ask("run_detail", project=P, run=run)
        for act in ("RerunFailed", "Rerun", "Cancel"):
            ask("act_on_run", project=P, run=run, act=act)


def threads(d):
    ask = d.ask
    ask("pull", thread=T)
    d.git("switch", "-qc", "topic")
    ask("pull", thread=T)
    d.says(["policy/evaluations", 403, "", ""])
    ask("pull", "without its rules", thread=T)
    d.says()
    d.git("switch", "-qc", "old")
    ask("pull", "one that has ended", thread=T)
    d.git("switch", "-q", "topic")
    d.git("config", "remote.origin.pushurl", d.server)
    d.write("new.txt", "new\n")
    ask("commit_part", thread=T, message="New", paths=["new.txt"])
    ask("outgoing", thread=T)
    ask("open_pull", thread=T, title=" It ", body=" Why ", draft=True)
    ask("open_pull", thread=T, title="It")
    ask("ready_pull", thread=T, number=7)
    ask("merge_pull", thread=T, number=7, head="c0ffee", how="Squash")
    ask("merge_pull", thread=T, number=7, head="", how="Merge")
    d.git("switch", "-q", "main")
    taken = os.path.join(d.top, "taken")
    d.git("-C", taken, "remote", "set-url", "origin", ADDRESS)
    d.git("-C", taken, "config", "url.%s.insteadOf" % d.server.replace("\\", "/"), ADDRESS)
    for at in (7, 8, 9):
        # None of the commits is here yet.
        ask("pull_diff", project=TAKEN, number=at)
    ask("take_pull", project=TAKEN, number=7)
    ask("take_pull", project=TAKEN, number=8, switch=True)
    ask("take_pull", project=TAKEN, number=404)
    d.heard.append(("branches", d.git("-C", taken, "for-each-ref", "--format=%(refname) %(upstream) %(tree)")))


def hosts(d):
    ask = d.ask
    ask("hosts")
    ask("forge_hosts")
    d.says(["az account show", 1, "", "Please run 'az login'"])
    ask("forge_hosts", "without a sign-in")
    d.says()
    for address in ("git@ssh.dev.azure.com:v3/work/My%20Project/app", "https://work.visualstudio.com/DefaultCollection/My%20Project/_git/app", "https://work.visualstudio.com/_git/app", "https://dev.azure.com/work/My%20Project/_wiki/app", "https://dev.azure.com/other/_git/app"):
        d.git("remote", "set-url", "origin", address)
        ask("runs", address, project=P)
        ask("issue_detail", address, project=P, number=4)
    d.git("remote", "set-url", "origin", ADDRESS)
    bare = os.path.join(d.top, "bare")
    d.git("init", "-qb", "main", bare)
    azure = {"kind": "azure", "name": "dev.azure.com"}
    for name in ("work/My Project/x", "work/My Project/taken", "work/x", "x", "work//x"):
        ask("publish", name, thread=V, publish={"host": azure, "repository": name, "private": True, "remote": "origin"})
    ask("publish_project", project=BARE, publish={"host": azure, "repository": "work/My Project/y", "private": False, "remote": "other", "ssh": True})
    d.heard.append(("remotes", d.git("-C", bare, "remote", "-v")))


def troubles(d):
    ask = d.ask

    def some(why):
        for call, more in (("runs", {}), ("pulls", {}), ("pull_detail", {"number": 7}), ("pull_diff", {"number": 7}), ("act_on_run", {"run": 1, "act": "Cancel"}), ("merge_on_page", {"number": 7, "head": "c0ffee", "act": {"Merge": {"how": "Squash", "delete": True}}})):
            ask(call, why, project=P, **more)
        ask("pull", why, thread=T)

    for status, out, error in ((203, "<html>", ""), (302, "", ""), (401, "", ""), (500, "<html>", ""), (404, '{"message":""}', ""), (200, "odd", ""), (200, "", ""), (200, '{"value":{}}', ""), (0, "", "curl: (6) Could not resolve host")):
        d.says(["https://", status, out, error])
        some("%d %s%s" % (status, out, error))
    d.says()

    def anew(why, **more):
        d.end()
        d.space["ENVIRONMENT"].update(more)
        d.begin()
        some(why)
        ask("forge_hosts", why)

    for error in ("ERROR: Please run 'az login' to setup account.", "ERROR: odd\nmore\n"):
        d.says(["get-access-token", 1, "", error])
        anew(error)
    d.says(["get-access-token", 0, "a b\n", ""])
    anew("no pass")
    d.says()
    os.remove(os.path.join(d.programs, "az.cmd"))
    anew("without az")
    anew("with a token", AZURE_DEVOPS_EXT_PAT="tok-own")


forge["Daemon"], forge["story"] = Daemon, story
if __name__ == "__main__":
    forge["main"]()
