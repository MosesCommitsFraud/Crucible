"""Stands in the place of `az` and of the `curl` that Azure DevOps is asked with. Notes what it was asked in the file that
`STAND_IN_ASKED` names, and answers from here or as the JSON in `STAND_IN_ASKED`.says wants it:
`[[part of what is asked, exit code or status, output, error], …]`."""
import json
import os
import sys
import time
from urllib.parse import parse_qsl, unquote


def note_down(note):
    """Several run at the same time, and Windows appends in two steps, so they take turns."""
    turn = os.environ["STAND_IN_ASKED"] + ".turn"
    while True:
        try:
            os.close(os.open(turn, os.O_CREAT | os.O_EXCL))
            break
        except OSError:
            time.sleep(0.005)
    with open(os.environ["STAND_IN_ASKED"], "ab", buffering=0) as file:
        file.write(json.dumps(note).encode() + b"\n")
    os.remove(turn)


def say(out, error="", code=0):
    sys.stdout.buffer.write(out.encode())
    sys.stdout.flush()
    sys.stderr.buffer.write(error.encode())
    sys.exit(code)


def wanted(asked):
    if os.path.exists(says := os.environ["STAND_IN_ASKED"] + ".says"):
        for part, code, out, error in json.load(open(says, encoding="utf-8")):
            if part in asked:
                return code, out, error


args = sys.argv[1:]
if args[:1] != ["--disable"]:
    note_down({"args": ["az", *args]})
    if it := wanted("az " + " ".join(args)):
        say(it[1], it[2], it[0])
    say("pass-of-az\n" if "get-access-token" in args else "anna@work.org\n")

given = sys.stdin.buffer.read().decode()
config = {}
for line in given.splitlines():
    name, _, value = line.partition(" = ")
    config.setdefault(name, []).append(json.loads(value) if value.startswith('"') else value)
url, method, data = config["url"][0], config["request"][0], config.get("data-raw", [""])[0]
headers = sorted(config.get("header", []))
note_down({"args": ["curl", method, url, *headers], "input": data, "patience": config["max-time"]})


def answer(it, status=200, leads=""):
    say((it if isinstance(it, str) else json.dumps(it, ensure_ascii=False)) + "\n%d %s\n" % (status, leads))


def refuse(why, status):
    answer({"message": why, "typeKey": "It"}, status)


if it := wanted(method + " " + url + " " + data):
    if it[2]:
        say("", it[2], 6)
    answer(it[1], it[0])

BASE = "https://dev.azure.com/work/"
if not url.startswith(BASE):
    refuse("no such organization", 404)
where, _, more = url[len(BASE):].partition("?")
more = dict(parse_qsl(more, keep_blank_values=True))
where = unquote(where)
body = json.loads(data) if data else {}
if "refuse" in data:
    refuse("TF401: no “way”", 400)


def many(*all):
    return {"count": len(all), "value": list(all)}


def by(name, id):
    return {"displayName": name, "id": id, "uniqueName": name + "@work.org"}


ANNA, BEN, CLEO = by("Anna Ä", "id-anna"), by("Ben", "id-ben"), by("Cleo", "id-cleo")
STATUS = {7: "active", 8: "abandoned", 9: "completed", 10: "active"}
BASE_COMMIT, HEAD_COMMIT, MERGED_COMMIT = (os.environ.get("STAND_IN_COMMITS") or "a b c").split()


def pull(at):
    status = STATUS.get(at, "completed")
    it = {
        "pullRequestId": at, "title": "Lay out “%d”" % at, "status": status, "isDraft": at == 10, "description": "Why ü" + "x" * 61000 if at == 7 else "csv", "createdBy": ANNA if at == 7 else BEN, "creationDate": "2026-12-20T09:%02d:%02d.1234567Z" % (at // 60 % 60, at % 60),
        "sourceRefName": "refs/heads/topic" if at != 9 else "refs/heads/topic/a b", "targetRefName": "refs/heads/main", "mergeStatus": {8: "conflicts", 9: "succeeded", 10: "rejectedByPolicy"}.get(at, "succeeded"),
        "lastMergeSourceCommit": {"commitId": "c0ffee"}, "repository": {"id": "repo", "project": {"id": "proj", "visibility": "private" if at != 8 else "public"}},
        "reviewers": {7: [{**BEN, "vote": 10}, {**ANNA, "vote": 0, "isRequired": True}], 8: [{**BEN, "vote": -5}], 9: [{**CLEO, "vote": 5}]}.get(at, []), "labels": [{"name": "bug", "active": True}, {"id": "x"}] if at in (7, 9) else [],
    }
    if status != "active":
        it["closedDate"] = "2026-12-21T09:%02d:%02dZ" % (at // 60 % 60, at % 60)
    if at == 8:
        it["forkSource"] = {"repository": {"id": "other"}}
    if at == 9:
        it["completionOptions"] = {"mergeStrategy": "squash", "deleteSourceBranch": True}
        it["autoCompleteSetBy"] = BEN
    if at == 10:
        it["completionOptions"] = {"squashMerge": True}
        it["autoCompleteSetBy"] = by("", "00000000-0000-0000-0000-000000000000")
    return it


def remark(text, at, who=BEN, **more):
    return {"id": at, "content": text, "author": who, "publishedDate": "2026-12-20T09:00:%02d.5Z" % at, "commentType": "text", **more}


def on(path, right=None, left=None):
    return {"filePath": path, "rightFileEnd": right and {"line": right, "offset": 1}, "leftFileEnd": left and {"line": left, "offset": 1}}


THREADS = many(
    {"id": 1, "status": "active", "threadContext": on("/b.rs", 12), "comments": [remark("Why this?", 1), remark("Because", 3, ANNA)]}, {"id": 2, "threadContext": None, "comments": [remark("Looks good", 2)]},
    {"id": 3, "comments": [remark("Anna joined", 4, commentType="system")]}, {"id": 4, "status": "fixed", "threadContext": on("/a.rs", None, 4), "comments": [remark("Gone", 5), remark(" ", 6)]},
    {"id": 5, "threadContext": on("/c.rs"), "comments": [remark("Whole file", 7)]}, {"id": 6, "isDeleted": True, "threadContext": on("/a.rs", 1), "comments": [remark("Away", 8)]}, {"id": 7, "isDeleted": True, "comments": [remark("Away too", 8)]},
    {"id": 8, "publishedDate": "2026-12-20T09:00:09Z", "comments": [remark("Ben voted 10", 9, commentType="system")], "identities": {"1": BEN},
     "properties": {"CodeReviewThreadType": {"$type": "s", "$value": "VoteUpdate"}, "CodeReviewVoteResult": {"$value": "10"}, "CodeReviewVotedByIdentity": {"$value": "1"}}},
    {"id": 9, "publishedDate": "2026-12-20T09:00:10Z", "comments": [], "properties": {"CodeReviewThreadType": {"$value": "VoteUpdate"}, "CodeReviewVoteResult": {"$value": "-5"}, "CodeReviewVotedByDisplayName": {"$value": "Cleo"}}},
    {"id": 10, "comments": [], "properties": {"CodeReviewThreadType": {"$value": "VoteUpdate"}, "CodeReviewVoteResult": {"$value": "0"}, "CodeReviewVotedByDisplayName": {"$value": "Cleo"}}},
    {"id": 11, "status": "byDesign", "threadContext": on("/a.rs", 2, 3), "comments": [remark("Deleted", 11, isDeleted=True), remark("Stays", 12)]})
BUILD, STATE, WAYS = "0609b952-1397-4640-95ec-e00a01b2c241", "cbdc66da-9728-4af8-aada-9a5a32e4a226", "fa4e907d-c16b-4a4c-9dfa-4916e5d171ab"


def rule(status, kind, blocking=False, settings=None, context=None, **more):
    return {"status": status, "context": context, "configuration": {"isEnabled": True, "isDeleted": False, "isBlocking": blocking, "type": {"id": kind, "displayName": "Build"}, "settings": settings or {}, **more}}


RULES = many(
    rule("approved", BUILD, True, {"displayName": "All tests"}, {"buildId": 5}), rule("rejected", BUILD, settings={"displayName": None}, context={"buildId": 6, "buildDefinitionName": "slow"}), rule("queued", BUILD, settings={"displayName": "by hand", "manualQueueOnly": True}),
    rule("queued", BUILD, True, {"displayName": "by hand too", "manualQueueOnly": True}), rule("running", STATE, settings={"statusName": "scan", "defaultDisplayName": " "}), rule("notApplicable", STATE), rule("rejected", BUILD, True, {"displayName": "off"}, isEnabled=False),
    rule("queued", "people", True), rule("approved", WAYS, True, {"allowSquash": True, "allowRebase": True}), rule("approved", WAYS, True, {"allowNoFastForward": True}))
STATUSES = many({"state": "succeeded", "context": {"name": "ci"}, "targetUrl": "https://ci.example.com/1"}, {"state": "failed", "context": {"name": "ci"}, "targetUrl": "http://ci.example.com/2"}, {"state": "failed", "context": {"name": "scan"}}, {"state": "notSet", "context": {"name": "odd"}}, {"context": {"name": "none"}})
COMMITS = many({"commitId": "beef", "comment": "Lay out\r\nmore", "author": {"name": "Ben", "date": "2026-12-19T09:00:00Z"}, "committer": {"date": "2026-12-19T10:00:00Z"}}, {"commitId": "cafe", "comment": "Begin", "author": {"name": "Anna", "date": "2026-12-18T09:00:00Z"}}, {"comment": "odd"})

KINDS = many(*({"name": name, "isDisabled": off, "states": [{"name": a, "category": b} for a, b in (("New", "Proposed"), ("Active", "InProgress"), ("Resolved", "Resolved"), ("Closed", "Completed"), ("Don't", "Completed"), ("Removed", "Removed"))[:cut]]}
              for name, off, cut in (("Issue", True, 6), ("Task", False, 2), ("Bug", False, 5), ("Epic", False, 6))))
PAGE_TEXT = "<div>It <b>crashes</b> &amp; burns&nbsp;&#8230;</div><div><br></div><ul><li>one</li><li>two <a href=\"https://a.b/?x=1&amp;y=2\">here</a></li></ul>"


def item(at, whole=False):
    closed = at % 2 == 0
    fields = {
        "System.Id": at, "System.Title": "Crash %d" % at, "System.State": "Removed" if at == 6 else "Closed" if closed else "Active", "System.CreatedBy": ANNA, "System.Tags": "bug; ui ;", "System.ChangedDate": "2026-12-20T09:00:00.5Z",
        "System.CommentCount": 2, "System.WorkItemType": "Epic" if at == 6 else "Bug" if at != 5 else "Task", "System.CreatedDate": "2026-12-01T09:00:00Z"}
    if closed:
        fields["Microsoft.VSTS.Common.ClosedDate"] = "2026-12-21T09:00:00Z"
        fields["System.AssignedTo"] = BEN
    if not whole:
        return {"id": at, "fields": fields}
    if at == 3:
        fields["Microsoft.VSTS.TCM.ReproSteps"] = PAGE_TEXT
    if at == 4:
        fields["System.Description"] = "It *is* <b>"
    link = lambda kind, at: {"rel": "System.LinkTypes." + kind, "url": BASE + "_apis/wit/workItems/%s" % at}
    return {"id": at, "fields": fields, "multilineFieldsFormat": {"System.Description": "Markdown"},
            "relations": [link("Hierarchy-Reverse", 6), link("Hierarchy-Forward", 5), link("Hierarchy-Forward", 4), link("Dependency-Reverse", 8), link("Dependency-Forward", 9), link("Dependency-Forward", 99), link("Related", 10), link("Hierarchy-Forward", "x")] if at == 3 else None}


def build(at):
    return {"id": at, "buildNumber": "2026.%d" % at, "definition": {"id": 3, "name": "CI"}, "sourceBranch": "refs/heads/main" if at != 2 else "refs/pull/7/merge", "sourceVersion": "beef", "reason": "individualCI", "queueTime": "2026-12-20T09:00:%02d.7Z" % at,
            "status": {2: "inProgress", 3: "notStarted", 4: "cancelling"}.get(at, "completed"), "result": {1: "failed", 5: "succeeded", 6: "canceled", 7: "partiallySucceeded"}.get(at),
            "triggerInfo": {1: {"ci.message": "Fix it\n\nmore"}, 2: {"pr.title": "Lay out"}, 5: {"ci.message": "", "pr.title": "x"}}.get(at, {})}


def record(kind, id, parent, name, state, result, order, start=None, log=None):
    return {"type": kind, "id": id, "parentId": parent, "name": name, "state": state, "result": result, "order": order, "startTime": start and "2026-12-20T09:00:%02dZ" % start, "log": log and {"id": log}}


TIMELINE = {"records": [
    record("Task", "t2", "j1", "Test", "completed", "failed", 3, 5, 12), record("Task", "t1", "j1", "Build", "completed", "succeeded", 2, 4, 11), record("Job", "j2", "s1", "windows", "pending", None, 2), record("Job", "j1", "s1", "linux", "completed", "failed", 1, 3, 10),
    record("Stage", "s1", None, "all", "inProgress", None, 1, 2), record("Task", "t3", "j3", "Check", "completed", "succeededWithIssues", None, 2, 13), record("Job", "j3", "s1", "mac", "completed", "abandoned", 3, 2), record("Task", "t4", "j2", "Later", "pending", None, 1)]}

project, _, rest = where.partition("/_apis/")
if where.startswith("_apis/"):
    if where == "_apis/connectionData":
        answer({"authenticatedUser": ANNA})
    if where.endswith("/members"):
        answer(many({"identity": ANNA}, {"identity": BEN}, {"identity": {"id": "x"}}))
    if where == "_apis/projects/My Project":
        answer({"id": "proj", "defaultTeam": {"id": "team-1"}})
    refuse("no such project", 404)
if project != "My Project":
    refuse("no such project “%s”" % project, 404)
if rest == "git/repositories":
    if body["name"] == "taken":
        refuse("TF400948: it is there", 409)
    answer({"name": body["name"], "project": {"name": project}, "webUrl": BASE + "My%20Project/_git/" + body["name"], "sshUrl": "git@ssh.dev.azure.com:v3/work/My%20Project/" + body["name"], "remoteUrl": "https://work@dev.azure.com/work/My%20Project/_git/" + body["name"]}, 201)
if rest == "git/repositories/app":
    answer({"id": "repo-1", "name": "app"})
if rest == "git/policy/configurations":
    answer(many({"isEnabled": True, "isBlocking": True}) if more["refName"] == "refs/heads/main" else many({"isEnabled": False, "isBlocking": True}))
if rest == "policy/evaluations":
    answer(RULES if more["artifactId"].endswith("/7") else many())
if rest == "wit/tags":
    answer(many({"name": "bug"}, {"name": "ui"}, {"id": "x"}))
if rest == "wit/workitemtypes":
    answer(KINDS)
if rest == "wit/wiql":
    answer({"workItems": [{"id": it} for it in (([] if "'none'" in body["query"] else [5, 3, 4, 6, 77]) if "'many'" not in body["query"] else range(300, 100, -1))][:int(more["$top"])]})
if rest == "wit/workitems" and method == "GET":
    answer(many(*(item(it) for it in sorted(map(int, more["ids"].split(","))) if it < 70 or it > 99)))
if rest.startswith("wit/workitems/$"):
    answer({"id": 12, "fields": {}})
if rest.startswith("wit/work"):
    _, _, at, *tail = rest.split("/")
    if int(at) == 404:
        refuse("TF401232: Work item 404 does not exist", 404)
    if tail:
        answer({"id": 9} if method == "POST" else {"comments": [{"text": PAGE_TEXT, "createdBy": BEN, "createdDate": "2026-12-20T09:00:01Z"}, {"text": "so *is* <it>", "format": "markdown", "createdBy": ANNA, "createdDate": "2026-12-20T09:00:02Z"}, {"text": "<br>"}, {"text": "x", "isDeleted": True}]})
    answer(item(int(at), True))
if rest == "build/builds":
    answer(many(*(build(it) for it in range(7, 0, -1)), {"buildNumber": "odd"}) if method == "GET" else build(8))
if rest.startswith("build/builds/"):
    _, _, at, *tail = rest.split("/")
    if int(at) == 404:
        refuse("no build", 404)
    if tail[:1] == ["timeline"]:
        answer(TIMELINE if at == "1" else "" if at == "2" else {"records": [it for it in TIMELINE["records"] if it["result"] != "failed"]})
    if tail[:1] == ["logs"]:
        answer("".join("2026-12-20T09:03:12.2500000Z line %d of %s\r\n" % (it, tail[1]) for it in range(450)) + "no time here\n##[error]nö")
    answer(build(int(at)))

part = "git/repositories/app/pullrequests"
if rest == part:
    if method == "POST":
        answer(pull(7), 201)
    status, skip = more["searchCriteria.status"], int(more.get("$skip", 0))
    if branch := more.get("searchCriteria.sourceRefName"):
        answer(many(*(pull(it) for it in (8, 9, 7))) if branch.endswith("/topic") else many(pull(9)) if branch.endswith("/old") else many())
    answer(many(*(pull(it) for it in (range(600 - skip, 550 - skip, -1) if status == "completed" else [it for it in (10, 9, 8, 7) if status in ("all", STATUS[it])]))))
if rest.startswith(part + "/"):
    at, *tail = rest[len(part) + 1:].split("/")
    at = int(at)
    if at == 404:
        refuse("TF401180: The requested pull request was not found.", 404)
    if tail == ["iterations"]:
        answer(many({"id": 2, "commonRefCommit": {"commitId": BASE_COMMIT}, "sourceRefCommit": {"commitId": {7: HEAD_COMMIT, 8: MERGED_COMMIT, 9: "0" * 39 + "1"}.get(at, "odd")}}, {"id": 1}) if at != 10 else many())
    if method != "GET":
        answer("" if method == "DELETE" else {"id": 1})
    if tail:
        answer({"threads": THREADS, "commits": COMMITS, "statuses": STATUSES, "reviewers": many(BEN, CLEO)}[tail[0]] if at == 7 or tail[0] == "reviewers" else many())
    answer(pull(at))
refuse("what is " + method + " " + where, 400)
