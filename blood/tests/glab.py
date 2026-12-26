"""Stands in the place of `glab`. Notes what it was asked in the file that `STAND_IN_ASKED` names, and answers from here or as
the JSON in `STAND_IN_ASKED`.says wants it: `[[part of what is asked, exit code, output, error], …]`."""
import json
import os
import sys
import tempfile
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


args = sys.argv[1:]
given = sys.stdin.read() if "-" in args else ""
asked = " ".join(args) + " " + given
here = os.path.normcase(os.path.realpath(os.getcwd()))
note = {"args": args, "input": given, "in": "temp" if here == os.path.normcase(os.path.realpath(tempfile.gettempdir())) else here,
        **{it: os.environ[it] for it in ("GITLAB_HOST", "GITLAB_TOKEN", "GITLAB_ACCESS_TOKEN", "OAUTH_TOKEN", "NO_PROMPT", "GLAB_CHECK_UPDATE") if it in os.environ}}
note_down(note)


def say(it, error="", code=0):
    sys.stdout.reconfigure(encoding="utf-8", newline="\n")
    sys.stdout.write(it if isinstance(it, str) else json.dumps(it, ensure_ascii=False))
    sys.stdout.flush()
    sys.stderr.reconfigure(encoding="utf-8")
    sys.stderr.write(error)
    sys.exit(code)


if os.path.exists(says := os.environ["STAND_IN_ASKED"] + ".says"):
    for part, code, out, error in json.load(open(says, encoding="utf-8")):
        if part in asked:
            say(out, error, code)

HOST = "https://gitlab.work.org"
if args[0] == "--version":
    say("glab 1.80.0 (2026-12-01)\nmore\n")
if args[:2] == ["config", "get"]:
    say("https://gitlab.work.org\n")
if args[:2] == ["auth", "status"]:
    if "--hostname" in args and args[-1] == "expired.work.org":
        say("", "expired.work.org\n  x expired.work.org: API call failed: 401\n", 1)
    known = "--hostname" not in args or args[-1] == "code.work.org"
    say("", "gitlab.work.org\n  ✓ Logged in to gitlab.work.org as anna (keyring)\n" if known else "x not logged in\n", 0 if known else 1)

method, path = args[args.index("--method") + 1], args[1]
where, _, wanted = path.partition("?")
wanted = dict(parse_qsl(wanted, keep_blank_values=True))
body = json.loads(given) if given else {}


def by(login, id=1):
    return {"id": id, "username": login}


def refuse(why, code):
    say(json.dumps({"message": why}), "glab: %s (HTTP %d)\n" % (why, code), 1)


STATES = {7: "opened", 8: "closed", 9: "merged", 10: "opened"}


def node(at):
    state = STATES.get(at, "merged")
    return {
        "iid": str(at), "sourceProjectId": 2 if at == 10 else 1, "targetProjectId": 1, "title": "Lay out “%d”" % at, "state": state, "draft": at == 10, "sourceBranch": "topic", "webUrl": "%s/team/app/-/merge_requests/%d" % (HOST, at), "targetBranch": "main",
        "diffHeadSha": "c0ffee", "conflicts": at == 8, "author": {"username": "anna" if at == 7 else "ben"}, "updatedAt": "2026-12-20T09:%02d:%02dZ" % (at // 60 % 60, at % 60), "createdAt": "2026-12-01T09:00:00Z",
        "mergedAt": "2026-12-21T09:00:00Z" if state == "merged" else None, "approved": at != 8, "approvedBy": {"nodes": [] if at == 10 else [{"username": "ben"}]},
        "reviewers": {"nodes": [{"username": "anna", "mergeRequestInteraction": {"reviewState": {9: "REVIEWED", 10: "REQUESTED_CHANGES"}.get(at, "UNREVIEWED")}}]},
        "headPipeline": {7: {"status": "RUNNING"}, 8: {"status": "FAILED"}, 9: {"status": "MANUAL"}}.get(at), "labels": {"nodes": [{"title": "bug", "color": "#d73a4a", "description": None}, {"color": "#fff"}]}}


def request(at):
    project = 1 if at != 8 else 2
    return {
        "iid": at, "title": "Draft: [WIP] Lay out" if at in (7, 10) else "It", "description": "Why ü" + "x" * 61000, "labels": ["bug", "ui"], "milestone": {"title": "v1"} if at == 7 else None, "state": STATES[at],
        "draft": at == 10, "author": by("anna" if at == 7 else "ben"), "reviewers": [by("ben", 3)], "assignees": [by("cleo", 4)], "changes_count": "1000+" if at == 7 else "3", "source_branch": "topic/a b" if at != 7 else "topic",
        "web_url": "%s/team/app/-/merge_requests/%d" % (HOST, at) if at != 10 else "odd", "detailed_merge_status": {7: "not_approved", 8: "conflict", 9: "mergeable", 10: "need_rebase"}[at], "merge_status": "can_be_merged",
        "has_conflicts": at == 8, "user": {"can_merge": at != 8}, "source_project_id": project, "target_project_id": 1, "force_remove_source_branch": at == 7, "merge_when_pipeline_succeeds": at == 9, "squash": at == 9,
        "head_pipeline": {"id": 50 + at, "project_id": project, "status": "failed", "web_url": HOST + "/p"} if at != 10 else None, "diff_refs": {"base_sha": "b", "head_sha": "c0ffee", "start_sha": "s"}}


def note(id, text, system=False, by_whom="ben", **more):
    return {"id": id, "body": text, "system": system, "author": by(by_whom), "created_at": "2026-12-20T09:00:%02d.250+01:00" % id, "resolvable": True, "resolved": False, **more}


TALKS = [{"id": "t1", "notes": [note(1, "Why this?", position={"new_path": "b.rs", "old_path": "a.rs", "new_line": 12, "old_line": None}), note(3, "Because", by_whom="anna")]},
         {"id": "t2", "notes": [note(2, "Looks good")]}, {"id": "t3", "notes": [note(4, "added 1 commit", True)]},
         {"id": "t4", "notes": [note(5, "Gone", resolved=True, position={"new_path": "a.rs", "old_path": "a.rs", "new_line": None, "old_line": 4}), note(6, " ")]},
         {"id": "t5", "notes": [note(7, "Whole file", position={"new_path": "a.rs", "old_path": "a.rs"})]}]
PATCH = "diff --git a/a.rs b/a.rs\n--- a/a.rs\n+++ b/a.rs\n@@ -1,3 +1,3 @@\n one\n-old\n+two\n three\n"
CHANGES = [{"old_path": "a.rs", "new_path": "b.rs", "diff": "@@ -1 +1 @@\n-a\n+b"}, {"old_path": "c", "new_path": "c", "new_file": True, "b_mode": "100755", "diff": "@@ -0,0 +1 @@\n+c\n"},
           {"old_path": "d", "new_path": "d", "deleted_file": True, "a_mode": "100644", "diff": "@@ -1 +0,0 @@\n-d\n"}, {"old_path": "e.png", "new_path": "e.png", "diff": ""}]


def job(id, name, status, **more):
    return {"id": id, "name": name, "stage": "test", "status": status, "allow_failure": False, "web_url": "%s/team/app/-/jobs/%d" % (HOST, id), **more}


JOBS = [job(11, "unit", "failed"), job(12, "lint", "failed", allow_failure=True), job(13, "slow", "running"), job(14, "skip", "skipped"), job(15, "stop", "canceled"), job(16, "click", "manual"), {"name": "odd"}]
TRACE = ("2026-12-20T09:03:12.250000Z 00O \x1b[0Ksection_start:1:prepare\r\x1b[0K\x1b[36mPreparing\x1b[0m\n2026-12-20T09:03:13.250000Z 01O $ make\nerror: nö\rlast\r\nsection_end:2:prepare\r\x1b[0K\n"
         + "".join("line %d\n" % it for it in range(500)))


def issue(at, listed=True):
    return {"iid": at, "title": "Crash", "state": "closed" if at == 4 else "opened", "author": by("anna"), "labels": [{"name": "bug", "color": "#d73a4a", "description": "Broken"}] if listed else ["bug", "ui"],
            "assignees": [by("ben" if at % 2 else "anna", 2)], "user_notes_count": 2, "created_at": "2026-12-01T09:00:00Z", "updated_at": "2026-12-20T09:00:00.000Z", "closed_at": "2026-12-21T09:00:00Z" if at == 4 else None,
            "web_url": "%s/team/app/-/issues/%d" % (HOST, at), "description": "It crashes", "issue_type": "incident" if at == 3 else "issue"}


def linked(at, kind, full):
    return {"iid": at, "title": "First", "state": "closed", "link_type": kind, "references": {"full": full}, "web_url": HOST + "/i"}


def related(at, state, **more):
    return {"iid": at, "title": "Fix", "state": state, "draft": False, "references": {"full": "team/lib!%d" % at}, "web_url": "%s/r/%d" % (HOST, at), **more}


def page(all):
    size, at = int(wanted.get("per_page", 20)), int(wanted.get("page", 1))
    return all[(at - 1) * size:at * size]


def graph():
    query, more = body["query"], body["variables"]
    if "mutation" in query:
        return {"data": {"mergeRequestSetReviewers": {"errors": []}}}
    found = {}
    if "sourceBranches" in query:
        found = {"nodes": [node(9), node(10), node(7)] if more["branch"] == "topic" else []}
    elif "headPipeline { passed" in query:
        return {"data": {"project": {"mergeRequest": {"headPipeline": {"passed": {"count": 3}, "failed": {"count": 1}, "all": {"count": 6}}}}}}
    elif "defaultMergeCommitMessage" in query:
        return {"data": {"project": {"mergeRequest": {"title": "Fix it", "defaultMergeCommitMessage": "Merge branch 'fix'", "defaultSquashCommitMessage": "Fix it\n\nCo-authored-by: Claude <noreply@anthropic.com>\nCo-authored-by: Anna <anna@example.org>"}}}}
    elif "diffStatsSummary" in query:
        found = {"nodes": [{"iid": it, "diffStatsSummary": {"additions": int(it) * 2, "deletions": 3}} for it in more["numbers"]]}
    elif "visibility" in query:
        found = {"nodes": [node(int(it)) for it in more["numbers"] if it != "404"]}
    return {"data": {"project": {"visibility": "private", "mergeRequests": found}}}


def one(rest):
    at, _, rest = rest.partition("/")
    if not at.isdigit() or int(at) not in STATES:
        refuse("404 Not found", 404)
    at = int(at)
    if method != "GET":
        refuse(["Another open merge request exists"], 409) if "refuse" in given else say({})
    match rest:
        case "": return request(at)
        case "discussions": return TALKS
        case "approvals": return {"approved_by": [{"user": by("dora")}, {"user": by("eva"), "approved_at": "2026-12-20T08:00:00Z"}], "updated_at": "2026-12-20T10:00:00Z"}
        case "commits": return [{"id": "c2", "title": "Two", "author_name": "Ben", "committed_date": "2026-12-20T09:03:12Z"}, {"id": "c1", "title": "One", "author_name": "Ann", "created_at": "2026-12-19T09:03:12Z"}, {}]
        case "raw_diffs": return PATCH if at == 7 else refuse("404 Not found", 404)
        case "changes": return {"changes": CHANGES}


def project():
    rest = where.split("/", 2)[2] if where.count("/") > 1 else ""
    kind, _, more = rest.partition("/")
    if kind == "merge_requests" and more:
        return one(more)
    if kind == "merge_requests" and method == "GET":
        listed = {"opened": [10, 7], "closed": [8], "merged": [9] + list(range(500, 630)), "all": [10, 9, 8, 7]}[wanted["state"]]
        return page([{"iid": it, "updated_at": node(it)["updatedAt"]} for it in listed])
    if method != "GET":
        if kind == "issues" and not more:
            return {"iid": 8}
        return refuse({"base": ["is wrong", "is odd"]}, 400) if "refuse" in given else say("" if method == "DELETE" else {})
    match kind:
        case "": return {"merge_method": "ff", "squash_option": "default_on", "default_branch": "main", "permissions": {"project_access": None, "group_access": {"access_level": 30}}}
        case "repository":
            if more.startswith("commits/"):
                return CHANGES
            branch = {"main": (True, False), "release/1": (True, True), "topic": (False, True)}.get(unquote(more.partition("/")[2]))
            return {"protected": branch[0], "can_push": branch[1]} if branch else refuse("404 Branch Not Found", 404)
        case "users": return [by("anna"), by("ben")]
        case "labels": return [{"name": "bug", "color": "#d73a4a", "description": "Broken"}]
        case "milestones": return [{"id": 5, "title": "v 2"}] if wanted.get("title") != "gone" else []
        case "issues":
            if not more:
                return page([issue(it) for it in range(3, 3 + (150 if "many" in wanted.get("search", "") else 4))])
            at, _, rest = more.partition("/")
            if int(at) > 100:
                refuse("404 Issue Not Found", 404)
            return {"": issue(int(at), False), "notes": [note(1, "closed", True), note(2, "Same here")], "links": [linked(4, "is_blocked_by", "team/lib#4"), linked(5, "blocks", "Team/App#5"), linked(6, "relates_to", "team/app#6")],
                    "related_merge_requests": [related(5, "opened"), related(6, "merged"), related(7, "opened", draft=True), related(8, "closed", web_url="file://x")], "closed_by": [related(6, "merged")]}[rest]
        case "releases":
            found = [{"tag_name": it, "name": it.upper(), "released_at": "2026-12-20T09:00:00Z", "upcoming_release": it == "v3", "description": "News", "author": by("anna"), "_links": {"self": HOST + "/rel"}} for it in ("v3", "v2", "v1", "")]
            return next((it for it in found if it["tag_name"] == unquote(more)), None) or refuse("404 Not Found", 404) if more else found
        case "pipelines":
            pipeline = lambda id, status, branch: {"id": id, "status": status, "ref": branch, "sha": "0123456789", "source": "push", "created_at": "2026-12-20T09:00:00Z", "web_url": HOST + "/p", **({"name": "Nightly"} if id == 3 else {})}
            if more.endswith("/jobs"):
                return JOBS
            found = [pipeline(3, "running", "main"), pipeline(2, "manual", "refs/merge-requests/7/head"), pipeline(1, "canceling", "main"), {}]
            return next(it for it in found if it.get("id") == int(more)) if more else found
        case "jobs": return TRACE if more == "11/trace" else refuse("404 Not Found", 404)


if where == "graphql":
    say(graph())
if where == "user":
    say(by("anna"))
if where == "users":
    say([by(wanted["username"], 9)] if wanted["username"] != "nobody" else [])
if where.startswith("namespaces/"):
    say({"id": 12}) if where.endswith("team") else refuse("404 Namespace Not Found", 404)
if where == "projects":
    say({"path_with_namespace": "team/" + body["path"], "web_url": HOST + "/team/" + body["path"], "ssh_url_to_repo": "git@gitlab.work.org:team/x.git", "http_url_to_repo": HOST + "/team/x.git"}) if body["path"] != "taken" else refuse({"name": ["has already been taken"]}, 400)
it = project()
say(it if it is not None else {})
