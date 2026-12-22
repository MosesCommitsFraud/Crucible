//! What GitHub only tells through GraphQL: what happened to an issue, which pull requests close it, and what the user
//! may do.

use crucible_proto::{Happened, IssueCan, IssueDetail, IssueEvent, IssuePull, PullState, Remark};
use serde_json::Value;

use crate::forge::{instant, remark};

pub const QUERY: &str = "query=query($owner: String!, $name: String!, $number: Int!) { \
    repository(owner: $owner, name: $name) { nameWithOwner viewerPermission issue(number: $number) { \
    id url state locked viewerCanUpdate viewerCanReact viewerCanClose viewerCanReopen \
    reactionGroups { content viewerHasReacted reactors { totalCount } } \
    comments(last: 100) { nodes { author { __typename login } id url viewerCanUpdate viewerCanReact \
    reactionGroups { content viewerHasReacted reactors { totalCount } } } } \
    closedByPullRequestsReferences(first: 20, includeClosedPrs: true) { nodes { ...linked } } \
    timelineItems(last: 100, itemTypes: [CLOSED_EVENT, REOPENED_EVENT, LABELED_EVENT, UNLABELED_EVENT, \
    ASSIGNED_EVENT, UNASSIGNED_EVENT, RENAMED_TITLE_EVENT, CROSS_REFERENCED_EVENT]) { nodes { __typename \
    ... on ClosedEvent { actor { login } createdAt } ... on ReopenedEvent { actor { login } createdAt } \
    ... on LabeledEvent { actor { login } createdAt label { name } } \
    ... on UnlabeledEvent { actor { login } createdAt label { name } } \
    ... on AssignedEvent { actor { login } createdAt assignee { ... on Actor { login } } } \
    ... on UnassignedEvent { actor { login } createdAt assignee { ... on Actor { login } } } \
    ... on RenamedTitleEvent { actor { login } createdAt currentTitle } \
    ... on CrossReferencedEvent { actor { login } createdAt source { __typename ...linked \
    ... on Issue { number url repository { nameWithOwner } } } } } } } } } \
    fragment linked on PullRequest { number title url state isDraft repository { nameWithOwner } }";

pub fn add(detail: &mut IssueDetail, said: &Value) {
    let repository = &said["data"]["repository"];
    let issue = &repository["issue"];
    if !issue.is_object() {
        return;
    }
    let list = |name: &str| issue[name]["nodes"].as_array().map_or(&[][..], Vec::as_slice);
    let known: Vec<Remark> = list("comments").iter().map(remark).collect();
    for it in detail.remarks.iter_mut().filter(|it| !it.id.is_empty()) {
        if let Some(known) = known.iter().find(|known| known.id == it.id) {
            (it.can_edit, it.can_react, it.bot) = (known.can_edit, known.can_react, known.bot);
            it.url.clone_from(&known.url);
            it.reactions.clone_from(&known.reactions);
        }
    }
    detail.about = Some(Box::new(remark(issue)));
    detail.pulls = list("closedByPullRequestsReferences").iter().filter_map(|it| pull(it, true)).collect();
    let own = repository["nameWithOwner"].as_str().unwrap_or_default();
    for it in list("timelineItems") {
        detail.events.extend(event(it, own));
        let source = &it["source"];
        if source["__typename"] == "PullRequest"
            && let Some(pull) = pull(source, false)
            && !detail.pulls.iter().any(|it| it.url == pull.url)
        {
            detail.pulls.push(pull);
        }
    }
    let yes = |name: &str| issue[name] == true;
    let has = |all: &[&str]| all.iter().any(|it| repository["viewerPermission"] == *it);
    let closes = if issue["state"] == "CLOSED" { "viewerCanReopen" } else { "viewerCanClose" };
    detail.can = IssueCan {
        comment: !yes("locked") || has(&["ADMIN", "MAINTAIN", "WRITE"]),
        close: yes(closes),
        reasons: true,
        duplicate: true,
        rename: yes("viewerCanUpdate"),
        describe: yes("viewerCanUpdate"),
        give: has(&["ADMIN", "MAINTAIN", "WRITE", "TRIAGE"]),
    };
}

fn pull(said: &Value, closes: bool) -> Option<IssuePull> {
    let word = |it: &Value| it.as_str().unwrap_or_default().to_owned();
    Some(IssuePull {
        number: said["number"].as_u64()?,
        title: word(&said["title"]),
        url: said["url"].as_str().filter(|it| it.starts_with("https://"))?.to_owned(),
        repository: word(&said["repository"]["nameWithOwner"]),
        state: match (said["state"].as_str()?, said["isDraft"] == true) {
            ("MERGED", _) => PullState::Merged,
            ("CLOSED", _) => PullState::Closed,
            (_, true) => PullState::Draft,
            _ => PullState::Open,
        },
        closes,
    })
}

fn event(said: &Value, own: &str) -> Option<IssueEvent> {
    let word = |it: &Value| it.as_str().unwrap_or_default().to_owned();
    let (mut what, mut url) = (String::new(), None);
    let kind = match said["__typename"].as_str()? {
        "ClosedEvent" => Happened::Closed,
        "ReopenedEvent" => Happened::Reopened,
        kind @ ("LabeledEvent" | "UnlabeledEvent") => {
            what = word(&said["label"]["name"]);
            if kind == "LabeledEvent" { Happened::Labeled } else { Happened::Unlabeled }
        }
        kind @ ("AssignedEvent" | "UnassignedEvent") => {
            what = word(&said["assignee"]["login"]);
            if kind == "AssignedEvent" { Happened::Assigned } else { Happened::Unassigned }
        }
        "RenamedTitleEvent" => {
            what = word(&said["currentTitle"]);
            Happened::Renamed
        }
        "CrossReferencedEvent" => {
            let source = &said["source"];
            if let Some(number) = source["number"].as_u64() {
                let place = word(&source["repository"]["nameWithOwner"]);
                let place = if place.eq_ignore_ascii_case(own) { "" } else { &place };
                what = format!("{place}#{number}");
                url = source["url"].as_str().filter(|it| it.starts_with("https://")).map(str::to_owned);
            }
            Happened::Referenced
        }
        _ => return None,
    };
    let at = said["createdAt"].as_str().and_then(instant)?;
    Some(IssueEvent { kind, by: word(&said["actor"]["login"]), at, what, url })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn answer(permission: &str, state: &str) -> Value {
        let by = json!({ "login": "ana" });
        let at = "1970-01-01T00:00:09Z";
        let linked = json!({ "__typename": "PullRequest", "number": 41, "title": "Fix it", "state": "MERGED",
            "url": "https://github.com/a/b/pull/41", "isDraft": false, "repository": { "nameWithOwner": "a/b" } });
        let other = json!({ "__typename": "Issue", "number": 3, "url": "https://github.com/c/d/issues/3",
            "repository": { "nameWithOwner": "c/d" } });
        json!({ "data": { "repository": { "nameWithOwner": "a/b", "viewerPermission": permission, "issue": {
            "id": "I_1", "url": "https://github.com/a/b/issues/7", "state": state, "locked": true,
            "viewerCanUpdate": false, "viewerCanReact": true, "viewerCanClose": true, "viewerCanReopen": false,
            "reactionGroups": [{ "content": "EYES", "viewerHasReacted": true, "reactors": { "totalCount": 1 } }],
            "comments": { "nodes": [{ "id": "IC_1", "url": "https://github.com/a/b/issues/7#issuecomment-1",
                "author": by, "viewerCanUpdate": true, "viewerCanReact": true, "reactionGroups": [] }] },
            "closedByPullRequestsReferences": { "nodes": [linked] },
            "timelineItems": { "nodes": [
                { "__typename": "LabeledEvent", "actor": by, "createdAt": at, "label": { "name": "bug" } },
                { "__typename": "CrossReferencedEvent", "actor": by, "createdAt": at, "source": linked },
                { "__typename": "CrossReferencedEvent", "actor": null, "createdAt": at, "source": other },
                { "__typename": "LockedEvent" },
            ] },
        } } } })
    }

    #[test]
    fn what_happened_and_what_one_may_do_are_added() {
        let remarks = vec![Remark { id: "IC_1".into(), body: "Hm".into(), ..Remark::default() }];
        let mut detail = IssueDetail { remarks, ..IssueDetail::default() };
        add(&mut detail, &answer("TRIAGE", "OPEN"));
        assert!(detail.remarks[0].can_edit && detail.remarks[0].body == "Hm");
        let about = detail.about.as_ref().unwrap();
        assert!(about.id == "I_1" && about.can_react && about.reactions[0].mine);
        // A pull request that closes it is not told twice.
        assert_eq!(detail.pulls.len(), 1);
        assert!(detail.pulls[0].closes && detail.pulls[0].state == PullState::Merged);
        let events: Vec<_> = detail.events.iter().map(|it| (it.kind, it.what.as_str(), it.at)).collect();
        assert_eq!(
            events,
            [
                (Happened::Labeled, "bug", 9_000),
                (Happened::Referenced, "#41", 9_000),
                (Happened::Referenced, "c/d#3", 9_000),
            ]
        );
        let can = detail.can;
        assert!(can.close && can.give && !can.comment && !can.describe);
        add(&mut detail, &answer("READ", "CLOSED"));
        assert!(!detail.can.close && !detail.can.give);
        let before = detail.clone();
        add(&mut detail, &json!({ "errors": [{ "message": "no" }] }));
        assert_eq!(detail, before);
    }
}
