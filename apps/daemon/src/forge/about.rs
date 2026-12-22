//! What GitHub only tells through GraphQL: the commits of a pull request, what the user may do with it, and which
//! remark is which.

use crucible_proto::{PullCan, PullCommit, PullDetail, PullState, Reaction, ReactionKind, Remark};
use serde_json::Value;

use super::instant;

/// Those of remarks on lines come with their discussions.
pub const QUERY: &str = "query=query($owner: String!, $name: String!, $number: Int!) { viewer { login } \
    repository(owner: $owner, name: $name) { viewerPermission pullRequest(number: $number) { changedFiles locked \
    viewerCanUpdate viewerCanClose viewerCanReopen viewerCanDeleteHeadRef headRef { name } \
    viewerDidAuthor isCrossRepository maintainerCanModify headRepositoryOwner { __typename } \
    commits(last: 100) { nodes { commit { oid messageHeadline committedDate additions deletions \
    author { name user { login } } } } } \
    comments(last: 100) { nodes { author { __typename login } id url viewerCanUpdate viewerCanReact \
    reactionGroups { content viewerHasReacted reactors { totalCount } } } } \
    reviews(last: 100) { nodes { author { __typename login } id url viewerCanUpdate viewerCanReact \
    reactionGroups { content viewerHasReacted reactors { totalCount } } } } } } }";

pub fn add(detail: &mut PullDetail, said: &Value) {
    let repository = &said["data"]["repository"];
    let pull = &repository["pullRequest"];
    if !pull.is_object() {
        return;
    }
    let list = |name: &str| pull[name]["nodes"].as_array().map_or(&[][..], Vec::as_slice);
    let known: Vec<Remark> = list("comments").iter().chain(list("reviews")).map(remark).collect();
    for it in detail.remarks.iter_mut().filter(|it| !it.id.is_empty()) {
        if let Some(known) = known.iter().find(|known| known.id == it.id) {
            (it.can_edit, it.can_react, it.bot) = (known.can_edit, known.can_react, known.bot);
            it.url.clone_from(&known.url);
            it.reactions.clone_from(&known.reactions);
        }
    }
    detail.me = said["data"]["viewer"]["login"].as_str().unwrap_or_default().to_owned();
    detail.files = pull["changedFiles"].as_u64().unwrap_or_default();
    detail.commits = list("commits").iter().filter_map(|it| commit(&it["commit"])).collect();
    let yes = |name: &str| pull[name] == true;
    let state = detail.pull.as_ref().map(|it| it.state);
    let ended = matches!(state, Some(PullState::Merged | PullState::Closed));
    let writes = ["ADMIN", "MAINTAIN", "WRITE"].iter().any(|it| repository["viewerPermission"] == *it);
    detail.can = PullCan {
        comment: !yes("locked") || writes,
        edit: yes("viewerCanUpdate"),
        close: !ended && yes("viewerCanClose"),
        reopen: state == Some(PullState::Closed) && yes("viewerCanReopen"),
        draft: state == Some(PullState::Open) && yes("viewerCanUpdate"),
        rerun: writes,
        delete_branch: ended && yes("viewerCanDeleteHeadRef") && pull["headRef"].is_object(),
        commits: true,
        revert: state == Some(PullState::Merged) && writes,
        // Known only once the runs are looked for.
        allow_runs: false,
        only_advises: !writes,
        // Servers of companies do not have them.
        artifacts: detail.pull.as_ref().is_some_and(|it| it.url.starts_with("https://github.com/")),
        maintainers: (!ended
            && ["viewerDidAuthor", "isCrossRepository"].iter().all(|it| yes(it))
            && pull["headRepositoryOwner"]["__typename"] == "User"
            && pull["headRef"].is_object())
        .then(|| yes("maintainerCanModify")),
    };
}

fn commit(said: &Value) -> Option<PullCommit> {
    let author = &said["author"];
    Some(PullCommit {
        id: said["oid"].as_str()?.to_owned(),
        title: said["messageHeadline"].as_str().unwrap_or_default().to_owned(),
        author: author["user"]["login"].as_str().or(author["name"].as_str()).unwrap_or_default().to_owned(),
        at: said["committedDate"].as_str().and_then(instant).unwrap_or_default(),
        added: said["additions"].as_u64().unwrap_or_default(),
        removed: said["deletions"].as_u64().unwrap_or_default(),
    })
}

/// What there is to know about a remark apart from what it says.
pub fn remark(said: &Value) -> Remark {
    let author = &said["author"];
    let bot =
        author["__typename"] == "Bot" || author["login"].as_str().is_some_and(|it| it.ends_with("[bot]"));
    let groups = said["reactionGroups"].as_array().map_or(&[][..], Vec::as_slice);
    let reaction = |it: &Value| {
        let count = it["reactors"]["totalCount"].as_u64().and_then(|it| u32::try_from(it).ok())?;
        let kind = ReactionKind::ALL.into_iter().find(|kind| it["content"] == name(*kind))?;
        (count > 0).then_some(Reaction { kind, count, mine: it["viewerHasReacted"] == true })
    };
    Remark {
        id: said["id"].as_str().unwrap_or_default().to_owned(),
        url: said["url"].as_str().filter(|it| it.starts_with("https://")).map(str::to_owned),
        bot,
        can_edit: said["viewerCanUpdate"] == true,
        can_react: said["viewerCanReact"] == true,
        reactions: groups.iter().filter_map(reaction).collect(),
        ..Remark::default()
    }
}

/// What GitHub calls a reaction.
pub fn name(kind: ReactionKind) -> &'static str {
    match kind {
        ReactionKind::ThumbsUp => "THUMBS_UP",
        ReactionKind::ThumbsDown => "THUMBS_DOWN",
        ReactionKind::Laugh => "LAUGH",
        ReactionKind::Hooray => "HOORAY",
        ReactionKind::Confused => "CONFUSED",
        ReactionKind::Heart => "HEART",
        ReactionKind::Rocket => "ROCKET",
        ReactionKind::Eyes => "EYES",
    }
}

#[cfg(test)]
mod tests {
    use crucible_proto::Pull;
    use serde_json::json;

    use super::*;

    fn answer(state: &str) -> Value {
        json!({ "data": { "viewer": { "login": "ana" }, "repository": { "viewerPermission": "READ", "pullRequest": {
            "changedFiles": 3, "locked": false, "viewerCanUpdate": true, "viewerCanClose": true,
            "viewerCanReopen": true, "viewerCanDeleteHeadRef": true, "state": state, "headRef": { "name": "fix" },
            "viewerDidAuthor": true, "isCrossRepository": true, "maintainerCanModify": true,
            "headRepositoryOwner": { "__typename": "User" },
            "commits": { "nodes": [{ "commit": { "oid": "1b0c665f", "messageHeadline": "Upgrade",
                "committedDate": "1970-01-01T00:00:09Z", "additions": 1, "deletions": 2,
                "author": { "name": "Ana B", "user": { "login": "ana" } } } }] },
            "comments": { "nodes": [{ "id": "IC_1", "url": "https://github.com/a/b/pull/7#issuecomment-1",
                "author": { "__typename": "Bot", "login": "checker" }, "viewerCanUpdate": false, "viewerCanReact": true,
                "reactionGroups": [
                    { "content": "HEART", "viewerHasReacted": true, "reactors": { "totalCount": 2 } },
                    { "content": "EYES", "viewerHasReacted": false, "reactors": { "totalCount": 0 } },
                ] }] },
            "reviews": { "nodes": [] },
        } } } })
    }

    #[test]
    fn commits_remarks_and_what_one_may_do_are_added() {
        let pull = |state| Some(Box::new(Pull { state, ..Pull::default() }));
        let remarks = vec![Remark { id: "IC_1".into(), body: "Hm".into(), ..Remark::default() }];
        let mut detail = PullDetail { pull: pull(PullState::Open), remarks, ..PullDetail::default() };
        add(&mut detail, &answer("OPEN"));
        assert_eq!(
            (detail.files, detail.commits[0].author.as_str(), detail.commits[0].at),
            (3, "ana", 9_000)
        );
        let it = &detail.remarks[0];
        assert!(it.bot && it.can_react && !it.can_edit && it.body == "Hm" && it.url.is_some());
        assert_eq!(it.reactions, [Reaction { kind: ReactionKind::Heart, count: 2, mine: true }]);
        let can = detail.can;
        assert!(can.close && can.draft && can.comment && !can.reopen && !can.rerun && !can.delete_branch);
        assert_eq!((can.maintainers, can.revert), (Some(true), false));
        assert!(detail.me == "ana" && can.only_advises, "who may only read does not decide");

        detail.pull = pull(PullState::Merged);
        add(&mut detail, &answer("MERGED"));
        assert!(detail.can.delete_branch && !detail.can.close && !detail.can.draft && !detail.can.reopen);
        assert_eq!(
            (detail.can.maintainers, detail.can.revert),
            (None, false),
            "only those who may write take it back"
        );
        // Without an answer nothing changes.
        let before = detail.clone();
        add(&mut detail, &json!({ "errors": [{ "message": "no" }] }));
        assert_eq!(detail, before);
    }
}
