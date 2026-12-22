//! The runs of the checks of a pull request that wait until somebody of the repository allows them, as GitHub wants
//! it for the changes of people who are new there.

use std::path::Path;

use crucible_proto::{Failure, Reason};
use serde_json::Value;

use super::{ask, in_path};

/// Which commit of which branch they run on. Without the branch, those of another pull request with the same commit
/// would be allowed as well.
struct Head {
    commit: String,
    branch: String,
    /// Whose repository the branch is in.
    owner: String,
}

impl Head {
    fn of(said: &Value) -> Option<Self> {
        let words = |it: &Value| it.as_str().filter(|it| !it.is_empty()).map(str::to_owned);
        Some(Self {
            commit: words(&said["headRefOid"])?,
            branch: words(&said["headRefName"])?,
            owner: words(&said["headRepositoryOwner"]["login"])?,
        })
    }

    async fn ask(folder: &Path, number: u64) -> Result<Self, Failure> {
        let fields = "headRefOid,headRefName,headRepositoryOwner";
        let said = ask(folder, &["pr", "view", &number.to_string(), "--json", fields]).await?;
        Self::of(&said).ok_or_else(|| Reason::Unknown.into())
    }

    /// The runs on it that wait.
    fn waiting(&self, said: &Value) -> Vec<u64> {
        let runs = said["workflow_runs"].as_array().map_or(&[][..], Vec::as_slice).iter();
        let owner = |it: &Value| {
            it["head_repository"]["owner"]["login"]
                .as_str()
                .is_some_and(|it| it.eq_ignore_ascii_case(&self.owner))
        };
        runs.filter(|it| it["head_sha"] == *self.commit && it["head_branch"] == *self.branch && owner(it))
            .filter_map(|it| it["id"].as_u64())
            .collect()
    }
}

async fn waiting(folder: &Path, head: &Head) -> Result<Vec<u64>, Failure> {
    let path = format!(
        "repos/{{owner}}/{{repo}}/actions/runs?head_sha={}&event=pull_request&status=action_required&per_page=100",
        in_path(&head.commit)
    );
    Ok(head.waiting(&ask(folder, &["api", &path]).await?))
}

/// Whether some wait. Where that cannot be known, nothing is offered.
pub async fn wait(folder: &Path, number: u64) -> bool {
    let Ok(head) = Head::ask(folder, number).await else { return false };
    waiting(folder, &head).await.is_ok_and(|it| !it.is_empty())
}

/// Lets those begin that wait on the commit it has right now.
pub async fn allow(folder: &Path, number: u64) -> Result<(), Failure> {
    let head = Head::ask(folder, number).await?;
    for run in waiting(folder, &head).await? {
        // Somebody may have pushed since, and nobody looked at that.
        if Head::ask(folder, number).await?.commit != head.commit {
            return Err(Reason::PullMoved.into());
        }
        super::act_on(
            folder,
            &["api", "-X", "POST", &format!("repos/{{owner}}/{{repo}}/actions/runs/{run}/approve")],
        )
        .await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn only_runs_of_its_own_branch_wait_for_it() {
        let head = Head::of(&json!({
            "headRefOid": "abc", "headRefName": "fix", "headRepositoryOwner": { "login": "ana" },
        }));
        let run = |id: u64, commit: &str, branch: &str, owner: &str| json!({ "id": id, "head_sha": commit, "head_branch": branch, "head_repository": { "owner": { "login": owner } } });
        let runs = [
            run(1, "abc", "fix", "Ana"),
            run(2, "abc", "other", "ana"),
            run(3, "abc", "fix", "bob"),
            run(4, "def", "fix", "ana"),
        ];
        assert_eq!(head.unwrap().waiting(&json!({ "workflow_runs": runs })), [1]);
        assert!(Head::of(&json!({ "headRefOid": "abc" })).is_none());
    }
}
