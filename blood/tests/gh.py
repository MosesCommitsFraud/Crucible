"""Stands in the place of `gh`. Notes what it was asked in the file that `STAND_IN_ASKED` names, and answers from here or as
the JSON in `STAND_IN_SAYS` wants it: `[[part of what is asked, exit code, output, error], …]`."""
import json
import os
import sys
import tempfile
import time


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
asked = " ".join(args)
given = sys.stdin.read() if "-" in args else ""
here = os.path.normcase(os.path.realpath(os.getcwd()))
note = {"args": args, "input": given, "in": "temp" if here == os.path.normcase(os.path.realpath(tempfile.gettempdir())) else here,
        **{it: os.environ[it] for it in ("GIT_DIR", "GH_TOKEN", "GH_HOST", "GH_ENTERPRISE_TOKEN", "GH_PROMPT_DISABLED", "GH_NO_UPDATE_NOTIFIER") if it in os.environ}}
note_down(note)


def say(it, error="", code=0):
    sys.stdout.reconfigure(encoding="utf-8", newline="\n")
    sys.stdout.write(it if isinstance(it, str) else json.dumps(it, ensure_ascii=False))
    sys.stdout.flush()
    sys.stderr.write(error)
    sys.exit(code)


if os.path.exists(says := os.environ["STAND_IN_ASKED"] + ".says"):
    for part, code, out, error in json.load(open(says, encoding="utf-8")):
        if part in asked:
            say(out, error, code)


def after(name):
    return args[args.index(name) + 1]


def by(login, **more):
    return {"login": login, "__typename": "User", **more}


GROUPS = [{"content": "EYES", "viewerHasReacted": True, "reactors": {"totalCount": 1}}, {"content": "HEART", "viewerHasReacted": False, "reactors": {"totalCount": 0}},
          {"content": "ODD", "viewerHasReacted": False, "reactors": {"totalCount": 3}}]
LABELS = [{"name": "bug", "color": "d73a4a", "description": "Something is broken"}, {"name": "odd", "color": "", "description": None}]
PULL = {
    "number": 7, "title": "Lay out “it”", "url": "https://github.com/o/r/pull/7", "state": "OPEN", "isDraft": False, "mergedAt": None, "closedAt": None, "baseRefName": "main",
    "headRefOid": "c0ffee", "mergeable": "CONFLICTING", "headRefName": "topic", "author": by("ana"), "updatedAt": "2026-12-20T09:03:12Z", "additions": 5, "deletions": 2,
    "reviewDecision": "CHANGES_REQUESTED", "createdAt": "2026-12-01T09:00:00Z", "labels": LABELS, "reviewRequests": [by("ana"), {"__typename": "Team", "name": "core"}],
    "assignees": [by("bob")], "milestone": {"title": "v1"}, "id": "PR_7", "body": "Why ü" + "x" * 70000, "headRepositoryOwner": {"login": "Ana"}, "isCrossRepository": False, "headRepository": {"name": "r"},
    "statusCheckRollup": [
        {"name": "Rules", "status": "COMPLETED", "conclusion": "SUCCESS", "detailsUrl": "https://github.com/o/r/actions/runs/5/job/61"},
        {"context": "deploy", "state": "PENDING", "targetUrl": "file:///x"}, {"name": "Tests", "status": "COMPLETED", "conclusion": "FAILURE", "detailsUrl": ""},
        {"name": "Skip", "status": "COMPLETED", "conclusion": "SKIPPED"}, {"name": "Stop", "status": "COMPLETED", "conclusion": "CANCELLED"},
        {"name": "Wait", "status": "COMPLETED", "conclusion": "ACTION_REQUIRED"}, {"name": "Runs", "status": "IN_PROGRESS", "conclusion": ""}, {"nothing": 1}],
    "comments": [{"id": "IC_1", "author": by("ada"), "body": "Later", "createdAt": "2026-12-20T10:00:00Z", "url": "https://github.com/o/r/pull/7#c1"}],
    "reviews": [{"id": "PRR_1", "author": by("bob"), "body": "", "state": "APPROVED", "submittedAt": "2026-12-20T09:30:00Z"},
                {"id": "PRR_2", "author": by("bob"), "body": "", "state": "COMMENTED", "submittedAt": "2026-12-20T09:31:00Z"},
                {"id": "PRR_3", "author": by("helper[bot]"), "body": "Old", "state": "DISMISSED", "submittedAt": "2026-12-20T09:32:00Z"}]}
PULLS = {7: PULL, 8: {**PULL, "number": 8, "url": "https://github.com/o/r/pull/8", "state": "CLOSED", "closedAt": "2026-12-20T11:00:00Z", "isCrossRepository": True, "headRepositoryOwner": {"login": "eve"}, "reviewRequests": []},
         9: {**PULL, "number": 9, "url": "https://github.com/o/r/pull/9", "state": "MERGED", "mergedAt": "2026-12-20T12:00:00Z", "author": by("bob"), "reviewRequests": [by("eve")]},
         10: {**PULL, "number": 10, "url": "https://github.com/o/r/pull/10", "isDraft": True, "author": None, "labels": [], "mergeable": "UNKNOWN", "reviewDecision": ""},
         11: {**PULL, "number": 11, "url": "https://github.com/o/r/pull/11", "headRefOid": "beef11", "headRefName": "ready", "mergeable": "MERGEABLE", "reviewDecision": "", "statusCheckRollup": PULL["statusCheckRollup"][:1]}}
ISSUE = {"number": 3, "title": "Crash", "state": "OPEN", "stateReason": "", "author": by("ana"), "labels": LABELS + [{"name": ""}], "assignees": [by("bob")], "createdAt": "2026-12-01T09:00:00Z",
         "updatedAt": "2026-12-20T09:00:00Z", "closedAt": None, "url": "https://github.com/o/r/issues/3", "body": "What happened",
         "comments": [{"id": "IC_5", "author": by("b"), "createdAt": "2026-12-20T10:00:00Z", "body": "later"}, {"id": "IC_4", "author": by("a"), "createdAt": "2026-12-20T09:00:00Z", "body": "first"},
                      {"id": "IC_6", "author": by("c"), "createdAt": "2026-12-20T11:00:00Z", "body": " "}]}
ISSUES = [ISSUE, {**ISSUE, "number": 4, "state": "CLOSED", "stateReason": "NOT_PLANNED", "closedAt": "2026-12-21T09:00:00Z", "comments": []}, {**ISSUE, "number": 5, "state": "CLOSED", "stateReason": "DUPLICATE"}]


def only(it):
    return {name: it[name] for name in after("--json").split(",") if name in it}


def searched(name):
    """The pull requests that a search finds, in pages of two."""
    search, first = next(it for it in args if it.startswith(name + "=")), int(next(it[6:] for it in args if it.startswith("first=")))
    found = [10] if "review-requested" in search else [9] if "author:@me" in search else [7, 8, 9]
    start = 2 if "after=two" in args else 0
    end = start + min(first, 2)
    counts = {"checkRunCountsByState": [{"state": "SUCCESS", "count": 2}, {"state": "FAILURE", "count": 1}, {"state": "CANCELLED", "count": 1}, {"state": "IN_PROGRESS", "count": 1}],
              "statusContextCountsByState": [{"state": "PENDING", "count": 1}]}
    nodes = [{**PULLS[it], "labels": {"nodes": PULLS[it]["labels"]}, "statusCheckRollup": {"contexts": counts}} for it in found[start:end]]
    if "mergeCommit {" in next(it for it in args if it.startswith("query=")):
        lines = {"mergeCommit": {"oid": "b2"}, "commits": {"nodes": [{"commit": {"parents": {"nodes": [{"oid": "a1"}]}}}]}}
        nodes = [{**it, **(lines if it["number"] == 7 else {"mergeCommit": None, "commits": {"nodes": []}})} for it in nodes]
    return {"nodes": nodes, "pageInfo": {"hasNextPage": end < len(found), "endCursor": "two"}}


def graph():
    query, number = next(it for it in args if it.startswith("query=")), int(next((it[7:] for it in args if it.startswith("number=")), 0))
    if "mutation" in query:
        return {"errors": [{"message": "Could not resolve"}]} if any(it in args for it in ("id=bad", "id=IC_bad")) else {"data": {}}
    remark = {"author": by("ada"), "url": "https://github.com/o/r/x", "viewerCanUpdate": True, "viewerCanReact": True, "reactionGroups": GROUPS}
    if "contributionCalendar" in query:
        weeks = [[("2025-12-21", 0), ("2025-12-22", 3)], [("2025-12-28", 12)], []]
        return {"data": {"viewer": {"login": "ana", "contributionsCollection": {"contributionCalendar": {"totalContributions": 15, "weeks": [{"contributionDays": [{"date": day, "contributionCount": count} for day, count in it]} for it in weeks]}}}}}
    if "reviewThreads" in query:
        line = {"isResolved": False, "isOutdated": False, "diffSide": "RIGHT"}
        return {"data": {"repository": {"pullRequest": {"reviewThreads": {"nodes": [
            {**line, "id": "T2", "isResolved": True, "path": "src/b.rs", "line": None, "originalLine": 3, "diffSide": "LEFT", "comments": {"nodes": [{**remark, "id": "R1", "body": "Gone", "createdAt": "2026-12-20T09:00:08Z"}]}},
            {**line, "id": "T1", "path": "src/a.rs", "line": 12, "comments": {"nodes": [{**remark, "id": "R2", "body": "Rename", "createdAt": "2026-12-20T09:00:07Z", "publishedAt": "2026-12-20T09:30:00Z"}, {**remark, "id": "R3", "body": " ", "createdAt": "2026-12-20T09:00:09Z"}]}},
            {**line, "id": "T3", "path": "src/c.rs", "line": 1, "comments": {"nodes": []}}]}}}}}
    if "viewerMergeBodyText" in query:
        return {"data": {"repository": {"pullRequest": {"isMergeQueueEnabled": False, "viewerMergeBodyText": "* One\n\nCo-authored-by: Claude <noreply@anthropic.com>" if number == 7 else "* One"}}}}
    if "mergeStateStatus" in query:
        return {"data": {"repository": {"squashMergeAllowed": True, "mergeCommitAllowed": True, "rebaseMergeAllowed": False, "deleteBranchOnMerge": True, "viewerDefaultMergeMethod": "MERGE", "pullRequest": {
            "mergeStateStatus": {7: "BEHIND", 8: "DIRTY", 9: "UNKNOWN", 11: "CLEAN"}.get(number, "BLOCKED"), "isCrossRepository": number in (8, 10), "isInMergeQueue": False, "autoMergeRequest": {"mergeMethod": "SQUASH"} if number == 10 else None,
            "viewerCanUpdateBranch": True, "viewerCanEnableAutoMerge": True, "timelineItems": {"nodes": [{"id": "D1", "createdAt": "2026-12-20T09:00:00Z", "reason": "FAILED"}] if number == 7 else []}}}}}
    if "behindBy" in query:
        return {"data": {"repository": {"pullRequest": {"state": PULLS[number]["state"], "baseRef": {"compare": {"behindBy": 4}}}}}}
    if "viewerViewedState" in query:
        first = "after=next" not in args
        return {"data": {"repository": {"pullRequest": {"files": {"pageInfo": {"hasNextPage": first, "endCursor": "next"}, "nodes": [
            {"path": "a" if first else "c", "viewerViewedState": "VIEWED"}, {"path": "b", "viewerViewedState": "DISMISSED"}]}}}}}
    if "timelineItems" in query:
        linked = {"__typename": "PullRequest", "number": 41, "title": "Fix it", "state": "MERGED", "url": "https://github.com/o/r/pull/41", "isDraft": False, "repository": {"nameWithOwner": "O/R"}}
        when = {"actor": by("ana"), "createdAt": "2026-12-20T09:00:00Z"}
        return {"data": {"repository": {"nameWithOwner": "o/r", "viewerPermission": "TRIAGE", "issue": {
            **remark, "id": "I_3", "state": "OPEN", "locked": True, "viewerCanClose": True, "viewerCanReopen": False, "comments": {"nodes": [{**remark, "id": "IC_4"}]}, "closedByPullRequestsReferences": {"nodes": [linked]},
            "timelineItems": {"nodes": [{**when, "__typename": "LabeledEvent", "label": {"name": "bug"}}, {**when, "__typename": "CrossReferencedEvent", "source": linked}, {**when, "__typename": "RenamedTitleEvent", "currentTitle": "Now"},
                {**when, "__typename": "CrossReferencedEvent", "source": {"__typename": "Issue", "number": 2, "url": "https://github.com/c/d/issues/2", "repository": {"nameWithOwner": "c/d"}}}, {**when, "__typename": "AssignedEvent", "assignee": by("bob")},
                {**when, "__typename": "CrossReferencedEvent", "source": {**linked, "number": 42, "url": "https://github.com/o/r/pull/42", "state": "OPEN", "isDraft": True}}, {"__typename": "LockedEvent"}, {**when, "__typename": "ClosedEvent"}]}}}}}
    if "pinnedIssues" in query:
        return {"data": {"repository": {"pinnedIssues": {"nodes": [{"issue": {"number": 4}}]}}}}
    if "nameWithOwner isPrivate" in query:
        about = {"viewer": {"login": "ana"}, "repository": {"nameWithOwner": "o/r", "isPrivate": True}}
        return {"data": {**about, **{name: searched(name) for name in ("all", "asked", "own") if name + ": search(" in query}}}
    commit = {"oid": "c0ffee", "messageHeadline": "One", "author": {"name": "Ana", "user": by("ana")}, "committedDate": "2026-12-20T09:00:00Z", "additions": 1, "deletions": 0}
    return {"data": {"viewer": {"login": "ana"}, "repository": {"viewerPermission": "WRITE", "pullRequest": {
        "changedFiles": 3, "locked": False, "viewerCanUpdate": True, "viewerDidAuthor": number == 10, "viewerCanClose": True, "viewerCanReopen": True, "viewerCanDeleteHeadRef": True, "isCrossRepository": number in (8, 10), "maintainerCanModify": True,
        "headRepositoryOwner": {"__typename": "User"}, "headRef": {"id": "R"}, "commits": {"nodes": [{"commit": commit}, {"commit": {**commit, "oid": "beef", "author": {"name": "Else", "user": None}}}]},
        "comments": {"nodes": [{**remark, "id": "IC_1"}]}, "reviews": {"nodes": [{**remark, "id": "PRR_3", "author": {"__typename": "Bot", "login": "helper"}}]}}}}}


def api():
    path = next(it for it in args[1:] if "/" in it or it.startswith("notifications") or it in ("graphql", "user"))
    if path == "graphql":
        return graph()
    if path == "user":
        token = os.environ.get("GH_TOKEN") or os.environ.get("GH_ENTERPRISE_TOKEN") or "tok-ana"
        return say(token[4:] + "\n") if token.startswith("tok-") else say("", "gh: Bad credentials (HTTP 401)\n", 1)
    if path.startswith("notifications?"):
        about = {"repository": {"full_name": "O/r", "html_url": "https://github.com/O/r"}, "updated_at": "2026-12-20T09:00:00Z"}
        return [{**about, "id": str(at), "unread": at % 2 == 1, "reason": why, "subject": {"title": "It", "type": kind, "url": "https://api.github.com/repos/O/r/x/%d" % at}} for at, (kind, why) in enumerate(
            (("Issue", "assign"), ("PullRequest", "review_requested"), ("Release", "subscribed"), ("Discussion", "team_mention"), ("Commit", "author"), ("CheckSuite", "ci_activity")))] + [{"id": "9", "subject": {}}]
    if path.startswith("notifications/"):
        return ""
    path = path.split("/", 3)[3] if path.count("/") > 2 else ""
    link = {"title": "Part", "state": "closed", "repository_url": "https://api.github.com/repos/a/b"}
    head = "HTTP/2.0 200 OK\r\nLink: <https://api.github.com/next>; rel=\"next\"\r\n\r\n"
    known = {
        "issues/3": {"type": {"name": "Bug"}, "sub_issues_summary": {"total": 2}, "issue_dependencies_summary": {"blocked_by": 1, "blocking": 0}},
        "issues/3/sub_issues": [{**link, "number": 11}, {**link, "number": 12, "state": "open"}], "issues/3/dependencies/blocked_by": [{**link, "number": 13, "repository": {"full_name": "e/f"}}],
        "issues/3/parent": {**link, "number": 1}, "issues": {"number": 77}, "assignees?per_page=100": [by("ana"), by("bob")], "milestones?state=open&per_page=100": [{"title": "v1"}],
        "branches/main": {"protected": True, "protection": {"enabled": True}}, "rules/branches/main": [{"type": "pull_request"}], "branches/topic": {"protected": False}, "rules/branches/topic": [],
        "actions/runs?head_sha=c0ffee&event=pull_request&status=action_required&per_page=100": {"workflow_runs": [
            {"id": 50, "head_sha": "c0ffee", "head_branch": "topic", "head_repository": {"owner": {"login": "ANA"}}}, {"id": 51, "head_sha": "c0ffee", "head_branch": "topic", "head_repository": {"owner": {"login": "eve"}}}]},
        "pulls?state=open&base=topic": [], "commits/beef": "diff --git a/b b/b\n+b\n",
    }
    if "/artifacts?" in path:
        one = {"name": "Report", "commit_oid": "c0ffee", "updated_by_actor": {"login": "mia"}}
        return head + json.dumps([{**one, "number": 1, "type": "generic", "body": "# Fine"}, {**one, "number": 2, "type": "embedded_html", "body": "<b>ü</b>"}, {**one, "number": 3, "type": "generic", "body": "a" * 70000}, {**one, "number": 4, "type": "archive", "body": ""}])
    if path.endswith("/reviews") and "refuse" in given:
        return say({"message": "Unprocessable", "errors": ["Can not approve your own pull request", {"message": "More"}]}, "gh: Unprocessable Entity (HTTP 422)\n", 1)
    if path in known:
        return known[path]
    return ("" if set(args) & {"DELETE", "POST", "PATCH"} else say({"message": "Not Found"}, "gh: Not Found (HTTP 404)\n", 1))


def answer():
    what = args[:2]
    if args == ["--version"]:
        return "gh version 2.60.1 (2026-10-25)\nhttps://github.com/cli/cli/releases/tag/v2.60.1\n"
    if what == ["auth", "status"]:
        one = {"state": "success", "host": "github.com", "tokenSource": "keyring", "active": False}
        return {"hosts": {"github.com": [{**one, "login": "ben"}, {**one, "login": "ana", "active": True}, {**one, "login": "gone", "state": "error", "error": "HTTP 401"}], "work.ghe.com": [{**one, "host": "work.ghe.com", "login": "ana-w", "active": True}]}}
    if what == ["auth", "token"]:
        return "tok-%s\n" % after("--user") if after("--user") != "gone" else say("", "no oauth token found\n", 1)
    if args[0] == "api":
        return api()
    if what == ["pr", "view"]:
        if args[2] == "--json" and os.environ.get("GIT_DIR", "").endswith("lone"):
            return say("", 'no pull requests found for branch "x"\n', 1)
        if args[2] == "--json" and os.path.exists(pulls := os.environ["STAND_IN_ASKED"] + ".pulls"):
            # The pull requests by the branch that is checked out, as Git writes it down.
            with open(os.path.join(os.environ["GIT_DIR"], "HEAD"), encoding="utf-8") as file:
                branch = file.read().strip().rsplit("/", 1)[-1]
            known = json.load(open(pulls, encoding="utf-8"))
            if branch in known:
                return only({**PULL, **known[branch]}) if known[branch] else say("", 'no pull requests found for branch "x"\n', 1)
        number = 7 if args[2] == "--json" else int(args[2])
        return only(PULLS[number]) if number in PULLS else say("", "GraphQL: Could not resolve to a PullRequest with the number of %d.\n" % number, 1)
    if what == ["pr", "list"]:
        if "--base" in args:
            return [{"number": 1}] if after("--base") == "taken" else []
        search = after("--search")
        found = [10] if "review-requested" in search else [9] if "author:@me" in search else [7, 8, 9]
        return [only(PULLS[it]) for it in found][:int(after("--limit"))]
    if what == ["pr", "diff"]:
        return "diff --git a/a b/a\n+ü\n"
    if what == ["label", "list"]:
        return LABELS
    if what == ["issue", "list"]:
        return [only(it) for it in ISSUES][:int(after("--limit"))]
    if what == ["issue", "view"]:
        return only(ISSUE) if args[2] == "3" else say("", "GraphQL: Could not resolve to an issue\n", 1)
    if what == ["release", "list"]:
        one = {"name": "Two", "isDraft": True, "isPrerelease": False, "isLatest": False, "createdAt": "2026-12-20T09:00:00Z", "publishedAt": "0001-01-01T00:00:00Z"}
        return [{**one, "tagName": "v2"}, {**one, "tagName": "v1", "isDraft": False, "isLatest": True, "publishedAt": "2026-12-02T09:00:00Z"}, {**one, "tagName": ""}]
    if what == ["release", "view"]:
        return {"body": "Notes", "url": "https://github.com/o/r/releases/v1", "author": by("ana"), "targetCommitish": "main"}
    if what == ["run", "list"]:
        one = {"workflowName": "CI", "displayTitle": "Fix it", "headBranch": "main", "event": "push", "conclusion": "", "createdAt": "2026-12-20T09:00:00Z", "url": "https://github.com/o/r/actions/runs/1"}
        return [{**one, "databaseId": at, "status": status, "conclusion": end} for at, (status, end) in enumerate((("completed", "failure"), ("completed", "success"), ("in_progress", ""), ("queued", ""), ("completed", "cancelled")))] + [{"workflowName": "x"}]
    if what == ["run", "view"] and "--json" in args:
        return {"jobs": [{"name": "Tests", "status": "completed", "conclusion": "failure", "url": "https://github.com/o/r/actions/runs/1/job/2", "steps": [{"name": "Checkout", "status": "completed", "conclusion": "success"}, {"name": "Upload", "status": "completed", "conclusion": "skipped"}]},
                         {"name": "Rules", "status": "in_progress", "conclusion": "", "url": "javascript:alert(1)"}]}
    if what[0] == "api" and args[-1].endswith("/jobs/63/logs"):
        if "--allow-escape-sequences" in args:
            return say("", "unknown flag: --allow-escape-sequences\n", 1)
        return "\ufeff" + "".join("2026-12-20T19:19:26.9796161Z %s\n" % it for it in ("Runner", "##[group]Run cargo test", "running 2 tests", "test a ... ok", "test b ... FAILED", "test result: FAILED", "##[error]exit code 1", "Post job cleanup.", "bye"))
    if what == ["run", "view"] and after("--job") == "63":
        return say("", "run 5 is still in progress; logs will be available when it is complete\n", 1)
    if what == ["run", "view"]:
        failed = "--log-failed" in args
        return "" if failed and after("--job") == "62" else "Rules\tRun cargo\t2026-12-20T19:19:26.9796161Z \x1b[31merror\x1b[0m: 2 ü\nRules\tRun cargo\t2026-12-20T19:19:27Z more\nplain line\n" + ("" if failed else "all\n")
    if what == ["repo", "create"] and "refuse" in args[2]:
        return say("", "GraphQL: Name already exists on this account (createRepository)\n", 1)
    if what == ["repo", "view"]:
        return {"nameWithOwner": args[2][11:], "url": "https://" + args[2], "sshUrl": "git@github.com:%s.git" % args[2][11:]}
    if any("refuse" in it for it in args) or "refuse" in given:
        return say("", "GraphQL: It is not allowed\n\n", 1)
    return ""


say(answer())
