"""Asks both daemons about a project on GitLab, and compares what they say, and what they asked `glab`.

    python gitlab.py <crucibled.exe in Rust> <crucibled.exe in Blood> <folder with stand_in.rs built as gh.exe, glab.exe and claude.exe> <folder of its own>

Windows only, needs Git, takes about a minute, and ends with 1 if something differs. `glab` is a stand-in, and Git may not
speak with any server. The folder must be empty or not there.
"""
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
forge = {"__name__": "forge", "__file__": os.path.join(HERE, "forge.py")}
exec(compile(open(forge["__file__"], encoding="utf-8").read(), "forge.py", "exec"), forge)
P, TAKEN, BARE, T, V, number = (forge[it] for it in ("P", "TAKEN", "BARE", "T", "V", "number"))
HOST = "https://gitlab.work.org"


class Daemon(forge["Daemon"]):
    def __init__(self, name, program):
        super().__init__(name, program)
        self.space["ENVIRONMENT"].update(STAND_IN_GLAB=os.path.join(HERE, "glab.py"), GITLAB_TOKEN="tok-usual")
        self.git("remote", "set-url", "origin", "git@gitlab.work.org:team/app.git")
        self.git("push", "-q", self.server, "main:refs/merge-requests/8/head")

    def questions(self):
        found = []
        for it in super().questions():
            it = json.loads(it)
            if "diffStatsSummary" in str(it.get("input")):
                # One asks for the lines along with the rest, the other only after it. The answer says whether they were asked for.
                continue
            if isinstance(it.get("input"), dict) and "query" in it["input"]:
                it["input"]["query"] = it["input"]["query"][:120]
            found.append(json.dumps(it, sort_keys=True, ensure_ascii=False))
        return sorted(found)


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
    ask("pulls", project=P, search={"which": "merged", "role": "author"})
    ask("pulls", project=P, search={"which": "open", "role": "reviewer", "words": " csv ü ", "traits": {"draft": False, "review": "refused", "passing": True, "author": "me", "labels": [["bug"], ["a", "b"]], "without": ["old", "x y"]}})
    ask("pulls", project=P, search={"traits": {"author": "@ben", "draft": True}})
    ask("pulls", project=P, search={})
    for at in (7, 8, 9, 10, 404):
        ask("pull_detail", project=P, number=at)
    for part in ("/discussions", "/approvals", "/commits", "projects/team%2Fapp --method", "visibility", "/jobs", "/branches/"):
        d.says([part, 1, '{"message":"403 Forbidden"}', "glab: 403 (HTTP 403)"])
        ask("pull_detail", "without " + part, project=P, number=8 if part == "/branches/" else 7)
    d.says()
    for at in (7, 8, 404):
        ask("pull_diff", project=P, number=at)
    ask("pull_diff", project=P, number=7, commit="beef")
    remark = "12"
    for act in ({"Comment": {"body": "Hm @x"}}, {"Comment": {"body": " "}}, {"Comment": {"body": "refuse"}}, {"Close": {}}, {"Close": {"body": "No"}}, {"Reopen": {"body": "refuse"}}, "Ready", "Draft", {"Rename": {"title": " x "}}, {"Rename": {"title": " "}},
                {"Describe": {"body": ""}}, {"Reword": {"remark": remark, "body": "x"}}, {"Reword": {"remark": remark, "body": " "}}, {"React": {"remark": remark, "kind": "Eyes", "on": False}}, {"Rerun": {"url": HOST + "/team/other/-/jobs/61"}},
                {"Rerun": {"url": "https://a.example/61"}}, "DeleteBranch", "Revert", "AllowRuns", {"Seen": {"path": "a b", "seen": True}}, {"Maintainers": {"may": False}}):
        ask("act_on_pull", project=P, number=7, act=act)
    acts = ({"Merge": {"how": "Squash", "delete": True}}, {"Merge": {"how": "Rebase", "delete": False}}, {"Auto": "Merge"}, "StopAuto", "Update", "UpdateByRebase")
    for act in acts:
        ask("merge_on_page", project=P, number=7, head="c0ffee", act=act)
        ask("merge_on_page", "without a head", project=P, number=7, head="", act=act)
    d.run(command="set_repos", repos={"hosts": {}, "strip": False})
    ask("merge_on_page", "with all credits", project=P, number=7, head="c0ffee", act=acts[0])
    d.run(command="set_repos", repos={})
    remarks = [{"path": "a.rs", "removed": False, "from": 2, "to": 2, "text": "one"}, {"path": "a.rs", "removed": True, "from": 1, "to": 2, "text": "more\n"}]
    for verdict, more in (("RequestChanges", {"body": "Please", "remarks": remarks}), ("Approve", {}), ("Comment", {"body": "refuse"}), ("Comment", {"body": "x", "remarks": [{**remarks[0], "to": 40}]})):
        ask("review_pull", project=P, number=7, head="c0ffee", verdict=verdict, **more)
    ask("review_pull", project=P, number=7, head="other", verdict="Approve")
    ask("pull_options", project=P)
    for facet, name, on in (("Labels", "bug", True), ("Labels", "bug", False), ("Labels", "a,b", True), ("Reviewers", " dora ", True), ("Reviewers", "ben", False), ("Assignees", "nobody", True), ("Assignees", "cleo", False), ("Milestone", "v 2", True), ("Milestone", "gone", True), ("Milestone", "", False)):
        ask("edit_pull", project=P, number=7, edit={"facet": facet, "name": name, "on": on})
    for id in ("7/t1", "t1", "x/t1"):
        for act in ({"Answer": "@done"}, "Settle", "Reopen"):
            ask("discuss", project=P, discussion=id, act=act)
    for url in (HOST + "/team/app/-/jobs/11", HOST + "/team/app/-/jobs/12", "https://ci.example.com/team/app/-/jobs/11"):
        ask("check_log", project=P, url=url)
    ask("pull_artifacts", project=P, number=7, head="c0ffee", page=1)


def issues(d):
    ask = d.ask
    ask("issues", project=P)
    ask("issues", project=P, closed=True, search=" crash ", most=2)
    ask("issues", project=P, query={"role": "mentioned"})
    ask("issues", project=P, query={"role": "author", "labels": ["bug", "ui"], "newest": True})
    ask("issues", project=P, query={"role": "assigned"})
    ask("issues", project=P, query={"role": "assigned", "assignee": "ben"})
    ask("issues", project=P, query={"assignee": "@me", "closed": False})
    ask("issues", project=P, query={"words": "many"}, most=120)
    for at in (3, 4, 404):
        ask("issue_detail", project=P, number=at)
    d.says(["/links", 1, "", "no"], ["/closed_by", 1, "", "no"], ["related_merge", 0, "odd", ""])
    ask("issue_detail", "without the rest", project=P, number=3)
    d.says()
    ask("issue_templates", project=P)
    for more in ({"title": " New ", "body": "@b", "labels": ["bug", "a b"], "assignees": ["ana", "ben"]}, {"title": " "}, {"title": "x", "labels": ["a,b"]}, {"title": "x", "assignees": ["nobody"]}, {"title": "Plain"}):
        ask("create_issue", project=P, **more)
    for act in ({"act": "comment", "body": "Hm"}, {"act": "comment", "body": ""}, {"act": "close"}, {"act": "close", "not_planned": True}, {"act": "reopen"}, {"act": "rename", "title": " x "}, {"act": "rename", "title": " "}, {"act": "describe", "body": "refuse"},
                {"act": "react", "remark": "1", "kind": "Heart", "on": True}, {"act": "give", "change": {"facet": "Labels", "name": "bug", "on": True}}, {"act": "give", "change": {"facet": "Assignees", "name": "ben", "on": False}},
                {"act": "give", "change": {"facet": "Assignees", "name": "dora", "on": True}}, {"act": "give", "change": {"facet": "Milestone", "name": "v1", "on": True}}, {"act": "give", "change": {"facet": "Labels", "name": " ", "on": True}}):
        ask("act_on_issue", project=P, number=4, act=act)


def others(d):
    ask = d.ask
    d.says(["members/all", 0, json.dumps([{"username": "ana", "name": "Ana"}, {"username": "ben"}, {"name": "x"}]), ""])
    for what in ("People", "Labels", {"References": "#"}, {"References": "!"}, {"References": "?"}):
        for words in ("", " log in ", "7"):
            ask("suggest", project=P, what=what, words=words)
    d.says(["labels?", 1, "", "glab: 403 (HTTP 403)"])
    ask("suggest", project=P, what="Labels", words="")
    d.says()
    ask("release_notes", project=P, tag="v2", target="main")
    ask("releases", project=P)
    for tag in ("v2", "a/b"):
        ask("release_detail", project=P, tag=tag)
    release = {"tag": "v2", "name": "Two", "body": "News"}
    for more in ({"release": release}, {"release": {**release, "target": " dev "}}, {"was": "v2", "release": release}, {"was": "v1", "release": release}, {"release": {**release, "draft": True}}, {"release": {**release, "prerelease": True}}, {"release": {**release, "name": "refuse"}}):
        ask("save_release", project=P, **more)
    ask("delete_release", project=P, tag="v 1")
    ask("runs", project=P)
    ask("run_detail", project=P, run=1)
    for run in (1, 2):
        for act in ("RerunFailed", "Rerun", "Cancel"):
            ask("act_on_run", project=P, run=run, act=act)


def threads(d):
    ask = d.ask
    ask("pull", thread=T)
    d.git("switch", "-qc", "topic")
    ask("pull", thread=T)
    d.says(["headPipeline { passed", 1, "", "no"])
    ask("pull", "without its jobs", thread=T)
    d.says()
    d.write("new.txt", "new\n")
    ask("commit_part", thread=T, message="New", paths=["new.txt"])
    ask("outgoing", thread=T)
    # Its server is a folder here, so only what comes after the push is asked of `glab`.
    ask("open_pull", thread=T, title=" It ", body=" Why ", draft=True)
    ask("open_pull", thread=T, title="It")
    ask("ready_pull", thread=T, number=7)
    ask("merge_pull", thread=T, number=7, head="c0ffee", how="Squash")
    ask("merge_pull", thread=T, number=7, head="", how="Merge")
    d.git("switch", "-q", "main")
    d.git("-C", os.path.join(d.top, "taken"), "remote", "set-url", "origin", HOST + "/team/app.git")
    d.git("-C", os.path.join(d.top, "taken"), "config", "url.%s.insteadOf" % d.server.replace("\\", "/"), HOST + "/team/app.git")
    ask("take_pull", project=TAKEN, number=7)
    ask("take_pull", project=TAKEN, number=8, switch=True)
    ask("take_pull", project=TAKEN, number=404)
    d.heard.append(("branches", d.git("-C", os.path.join(d.top, "taken"), "for-each-ref", "--format=%(refname) %(upstream) %(tree)")))


def hosts(d):
    ask = d.ask
    ask("hosts")
    ask("forge_hosts")
    d.says(["config get", 1, "", "no"], ["api user", 1, "", "no"])
    ask("forge_hosts", "without a sign-in")
    d.says()
    for address in ("git@code.work.org:team/app.git", "https://code.work.org:8443/team/app.git", "https://expired.work.org/team/app.git", "git@else.work.org:team/app.git", "https://gitlab.com/a/b/c.git"):
        d.git("remote", "set-url", "origin", address)
        ask("runs", address, project=P)
        ask("releases", address, project=P)
    d.git("remote", "set-url", "origin", "git@gitlab.work.org:team/app.git")
    bare = os.path.join(d.top, "bare")
    d.git("init", "-qb", "main", bare)
    gitlab = {"kind": "gitlab", "name": "gitlab.work.org"}
    for name in ("team/x", "team/sub/x", "team/taken", "x"):
        ask("publish", name, thread=V, publish={"host": gitlab, "repository": name, "private": True, "remote": "origin"})
    ask("publish_project", project=BARE, publish={"host": gitlab, "repository": "team/y", "private": False, "remote": "other", "ssh": True})
    d.heard.append(("remotes", d.git("-C", bare, "remote", "-v")))


def troubles(d):
    ask = d.ask
    for out, error in (("", "could not be authenticated: run `glab auth login`"), ('{"message":"401 Unauthorized"}', "glab: 401 (HTTP 401)"), ("<html>", "glab: failed (HTTP 502)\n"), ('{"error":"invalid_token","error_description":"It ran out"}', "x"), ('{"message":{"a":["b"]}}', "x")):
        d.says(["api", 1, out, error])
        for call, more in (("runs", {}), ("pulls", {}), ("pull_detail", {"number": 7}), ("pull_diff", {"number": 7}), ("act_on_run", {"run": 1, "act": "Cancel"})):
            ask(call, error, project=P, **more)
        ask("pull", error, thread=T)
    for out in ('{"errors":[{"message":"Field \'x\' doesn\'t exist"}]}', '{"data":{"it":{"errors":["No"]}}}', '{"data":{}}', "", "odd"):
        d.says(["graphql", 0, out, ""])
        ask("pulls", out, project=P)
        ask("pull_detail", out, project=P, number=7)
        ask("pull", out, thread=T)
        ask("merge_on_page", out, project=P, number=7, head="c0ffee", act={"Merge": {"how": "Squash", "delete": True}})
    d.says()
    d.end()
    path = d.space["ENVIRONMENT"]["PATH"].split(";")
    d.space["ENVIRONMENT"]["PATH"] = ";".join(it for it in path if it != forge["turns"]["base"]["STAND_IN"])
    d.begin()
    for call, more in (("pulls", {}), ("issues", {}), ("runs", {}), ("pull_detail", {"number": 7}), ("act_on_run", {"run": 1, "act": "Rerun"})):
        ask(call, "without glab", project=P, **more)
    ask("forge_hosts", "without glab")


forge["Daemon"], forge["story"] = Daemon, story
if __name__ == "__main__":
    forge["main"]()
