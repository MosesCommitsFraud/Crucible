//! What is done with a pull request from its page, apart from merging it.

use std::path::Path;

use crucible_forge::Forge;
use crucible_proto::{Failure, PullAct, Reason};
use serde_json::Value;

use super::{FIELDS, about, ask, delete_branch, logs::job, read, refusal, runs, seen};
use crate::storage::refused;

/// What `gh` is asked to do: its arguments, and what goes into it.
struct Asked<'a> {
    arguments: Vec<String>,
    input: &'a str,
}

pub async fn act_on_pull(folder: &Path, number: u64, act: &PullAct) -> Result<(), Failure> {
    if let Some(it) = Forge::of(folder).await {
        return it.act_on_pull(number, act).await;
    }
    if let PullAct::Close { body } | PullAct::Reopen { body } = act
        && !body.trim().is_empty()
    {
        super::comment(folder, number, body).await?;
    }
    if let PullAct::DeleteBranch = act {
        let said = ask(folder, &["pr", "view", &number.to_string(), "--json", FIELDS]).await?;
        let branch = read(&said).map(|it| it.branch).filter(|it| !it.is_empty()).ok_or(Reason::Unknown)?;
        return delete_branch(folder, number, &branch).await;
    }
    match act {
        PullAct::Revert => return revert(folder, number).await,
        PullAct::AllowRuns => return runs::allow(folder, number).await,
        PullAct::Seen { path, seen } => return seen::mark(folder, number, path, *seen).await,
        _ => {}
    }
    let Asked { arguments, input } = asked(number, act).ok_or(Reason::Unknown)?;
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    if arguments[0] != "api" {
        return super::act(folder, &arguments, input).await.map_err(refused);
    }
    answered(&ask(folder, &arguments).await?)
}

/// GraphQL says what went wrong in what it answers.
pub(super) fn answered(said: &Value) -> Result<(), Failure> {
    match said["errors"].as_array().and_then(|it| it.first()) {
        Some(error) => Err(refusal(error["message"].as_str().unwrap_or("GitHub refused it"))),
        None => Ok(()),
    }
}

async fn revert(folder: &Path, number: u64) -> Result<(), Failure> {
    let said = ask(folder, &["pr", "view", &number.to_string(), "--json", "id"]).await?;
    let id = said["id"].as_str().ok_or(Reason::Unknown)?;
    let query =
        "query=mutation($id: ID!) { revertPullRequest(input: {pullRequestId: $id}) { clientMutationId } }";
    answered(&ask(folder, &["api", "graphql", "-f", &format!("id={id}"), "-f", query]).await?)
}

/// `None` if it makes no sense.
fn asked(number: u64, act: &PullAct) -> Option<Asked<'_>> {
    let number = number.to_string();
    let said = |arguments: &[&str]| arguments.iter().map(|it| (*it).to_owned()).collect::<Vec<_>>();
    let mut input = "";
    let arguments = match act {
        PullAct::Comment { body } => {
            input = Some(body.as_str()).filter(|it| !it.trim().is_empty())?;
            said(&["pr", "comment", &number, "--body-file", "-"])
        }
        PullAct::Close { .. } => said(&["pr", "close", &number]),
        PullAct::Reopen { .. } => said(&["pr", "reopen", &number]),
        PullAct::Ready => said(&["pr", "ready", &number]),
        PullAct::Draft => said(&["pr", "ready", &number, "--undo"]),
        PullAct::Rename { title } => {
            let title = Some(title.trim()).filter(|it| !it.is_empty() && !it.contains(['\n', '\r']))?;
            said(&["pr", "edit", &number, &format!("--title={title}")])
        }
        PullAct::Describe { body } => {
            input = body;
            said(&["pr", "edit", &number, "--body-file", "-"])
        }
        PullAct::Reword { remark, body } => {
            if body.trim().is_empty() {
                return None;
            }
            // What it is called says what it is.
            let (what, field) = match remark.split_once('_')?.0 {
                "IC" => ("updateIssueComment", "id"),
                "PRR" => ("updatePullRequestReview", "pullRequestReviewId"),
                "PRRC" => ("updatePullRequestReviewComment", "pullRequestReviewCommentId"),
                _ => return None,
            };
            let query = format!(
                "query=mutation($id: ID!, $body: String!) {{ {what}(input: {{{field}: $id, body: $body}}) \
                 {{ clientMutationId }} }}"
            );
            // Raw, so that `gh` reads no file for a text that starts with `@`.
            said(&[
                "api",
                "graphql",
                "-f",
                &format!("id={remark}"),
                "-f",
                &format!("body={body}"),
                "-f",
                &query,
            ])
        }
        PullAct::React { remark, kind, on } => {
            let what = if *on { "addReaction" } else { "removeReaction" };
            let query = format!(
                "query=mutation($id: ID!, $kind: ReactionContent!) {{ {what}(input: {{subjectId: $id, content: $kind}}) \
                 {{ clientMutationId }} }}"
            );
            let kind = format!("kind={}", about::name(*kind));
            said(&["api", "graphql", "-f", &format!("id={remark}"), "-f", &kind, "-f", &query])
        }
        PullAct::Rerun { url } => said(&["run", "rerun", "--job", job(url)?]),
        PullAct::Maintainers { may } => {
            let path = format!("repos/{{owner}}/{{repo}}/pulls/{number}");
            said(&["api", "-X", "PATCH", &path, "-F", &format!("maintainer_can_modify={may}")])
        }
        PullAct::DeleteBranch | PullAct::Revert | PullAct::AllowRuns | PullAct::Seen { .. } => return None,
    };
    Some(Asked { arguments, input })
}

#[cfg(test)]
mod tests {
    use crucible_proto::ReactionKind;

    use super::*;

    #[test]
    fn what_is_done_with_a_pull_request_is_asked_of_gh() {
        let said = |act: PullAct| asked(7, &act).map(|it| (it.arguments.join(" "), it.input.to_owned()));
        let plain = |act| said(act).unwrap().0;
        assert_eq!(plain(PullAct::Close { body: "No".into() }), "pr close 7");
        assert_eq!(plain(PullAct::Draft), "pr ready 7 --undo");
        assert_eq!(plain(PullAct::Rename { title: " --body x ".into() }), "pr edit 7 --title=--body x");
        assert!(said(PullAct::Rename { title: " ".into() }).is_none());
        assert!(said(PullAct::Comment { body: "\n".into() }).is_none());
        let described = said(PullAct::Describe { body: "@why".into() }).unwrap();
        assert_eq!(described, ("pr edit 7 --body-file -".into(), "@why".into()));
        assert_eq!(
            plain(PullAct::Maintainers { may: false }),
            "api -X PATCH repos/{owner}/{repo}/pulls/7 -F maintainer_can_modify=false"
        );
        let url = "https://github.com/a/b/actions/runs/5/job/61";
        assert_eq!(plain(PullAct::Rerun { url: url.into() }), "run rerun --job 61");
        assert!(said(PullAct::Rerun { url: "https://a.example/61".into() }).is_none());
    }

    #[test]
    fn a_remark_is_changed_as_what_it_is() {
        let said = |remark: &str| {
            asked(7, &PullAct::Reword { remark: remark.into(), body: "@x".into() })
                .map(|it| it.arguments.last().unwrap().clone())
        };
        assert!(said("IC_1").unwrap().contains("updateIssueComment(input: {id: $id"));
        assert!(said("PRRC_1").unwrap().contains("updatePullRequestReviewComment("));
        assert!(said("PRR_1").unwrap().contains("updatePullRequestReview("));
        assert!(said("X_1").is_none());
        let react = PullAct::React { remark: "IC_1".into(), kind: ReactionKind::Eyes, on: false };
        let asked = asked(7, &react).unwrap().arguments;
        assert!(asked.contains(&"kind=EYES".to_owned()) && asked.last().unwrap().contains("removeReaction("));
    }
}
