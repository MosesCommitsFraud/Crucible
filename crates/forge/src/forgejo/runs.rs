//! The runs of the workflows. Forgejo and Gitea name the parts of a run differently, and older versions tell nothing
//! about runs.

use crucible_proto::{Failure, Job, Reason, Run, RunAct, RunDetail, RunState};
use serde_json::Value;

use super::{Forgejo, MOST};
use crate::read::{instant, list, text};

impl Forgejo {
    pub async fn runs(&self) -> Result<Vec<Run>, Failure> {
        let said = self.offered("GET", &format!("actions/runs?{MOST}")).await?;
        Ok(list(&self.read(&said)?["workflow_runs"]).iter().filter_map(|it| self.read_run(it)).collect())
    }

    /// `NotOffered` if this version does not know the address.
    async fn offered(&self, method: &str, rest: &str) -> Result<String, Failure> {
        let path = self.at(rest);
        let answer = self.answer(method, &path, None).await?;
        if matches!(answer.status, 404 | 405) { Err(Reason::NotOffered.into()) } else { self.judge(answer) }
    }

    /// All jobs of a run, in their order.
    pub async fn jobs(&self, run: u64) -> Result<Value, Failure> {
        let said = self.offered("GET", &format!("actions/runs/{run}/jobs")).await?;
        let mut said = self.read(&said)?;
        Ok(if said.is_array() { said } else { said["jobs"].take() })
    }

    pub async fn run(&self, run: u64) -> Result<RunDetail, Failure> {
        let jobs = self.jobs(run).await?;
        let job = |it: &Value| Job {
            name: text(&it["name"]),
            state: state(it),
            url: self.address(&it["html_url"]).unwrap_or_default(),
            steps: list(&it["steps"]).iter().map(|it| (text(&it["name"]), state(it))).collect(),
        };
        Ok(RunDetail { jobs: list(&jobs).iter().map(job).collect() })
    }

    pub async fn act_on_run(&self, run: u64, act: RunAct) -> Result<(), Failure> {
        let act = match act {
            RunAct::Rerun => "rerun",
            RunAct::Cancel => "cancel",
            RunAct::RerunFailed => {
                let jobs = self.jobs(run).await?;
                for it in list(&jobs).iter().filter(|it| state(it) == RunState::Failed) {
                    let id = it["id"].as_u64().ok_or(Reason::NotOffered)?;
                    self.offered("POST", &format!("actions/jobs/{id}/rerun")).await?;
                }
                return Ok(());
            }
        };
        self.offered("POST", &format!("actions/runs/{run}/{act}")).await.map(drop)
    }

    fn read_run(&self, said: &Value) -> Option<Run> {
        let either =
            |names: [&str; 2]| names.into_iter().find_map(|it| said[it].as_str()).unwrap_or_default();
        // Gitea gives `test.yml@refs/heads/main`.
        let workflow = either(["workflow_id", "path"]).split('@').next().unwrap_or_default();
        Some(Run {
            id: said["id"].as_u64()?,
            workflow: workflow.rsplit('/').next().unwrap_or_default().to_owned(),
            title: either(["title", "display_title"]).to_owned(),
            branch: either(["prettyref", "head_branch"]).to_owned(),
            event: text(&said["event"]),
            state: state(said),
            at: instant(&said["created"]).or_else(|| instant(&said["started_at"])),
            url: self.address(&said["html_url"]).unwrap_or_default(),
        })
    }
}

/// Gitea says how something ended apart from that it did.
fn state(said: &Value) -> RunState {
    let ended = said["conclusion"].as_str().filter(|_| said["status"] == "completed");
    match ended.or(said["status"].as_str()).unwrap_or_default() {
        "success" => RunState::Passed,
        "failure" => RunState::Failed,
        "cancelled" => RunState::Cancelled,
        "skipped" => RunState::Skipped,
        "running" | "in_progress" => RunState::Running,
        _ => RunState::Waiting,
    }
}
