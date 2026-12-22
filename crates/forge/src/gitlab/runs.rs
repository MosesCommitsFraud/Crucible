//! Pipelines, which are called runs here.

use crucible_proto::{Failure, Job, Reason, Run, RunAct, RunDetail, RunState};
use serde_json::{Value, json};

use super::{ALL, GitLab, MOST};
use crate::read::{instant, list, text};

impl GitLab {
    pub async fn runs(&self) -> Result<Vec<Run>, Failure> {
        let said = self.ask(&self.at(&format!("pipelines?per_page={MOST}"))).await?;
        Ok(list(&said).iter().filter_map(run).collect())
    }

    fn run_at(&self, run: u64, rest: &str) -> String {
        self.at(&format!("pipelines/{run}{rest}"))
    }

    pub async fn run(&self, run: u64) -> Result<RunDetail, Failure> {
        let said = self.ask(&self.run_at(run, &format!("/jobs?{ALL}"))).await?;
        // They come the newest first.
        Ok(RunDetail { jobs: list(&said).iter().rev().filter_map(job).collect() })
    }

    pub async fn act_on_run(&self, run: u64, act: RunAct) -> Result<(), Failure> {
        match act {
            RunAct::RerunFailed => self.say("POST", &self.run_at(run, "/retry"), None).await.map(drop),
            RunAct::Cancel => self.say("POST", &self.run_at(run, "/cancel"), None).await.map(drop),
            // There is no such thing for a whole pipeline, only a new one for the same branch.
            RunAct::Rerun => {
                let said = self.ask(&self.run_at(run, "")).await?;
                // The one of a merge request belongs to no branch.
                let branch = said["ref"].as_str().filter(|it| !it.starts_with("refs/"));
                let branch = branch.ok_or(Reason::NotOffered)?;
                self.send("POST", &self.at("pipeline"), &json!({ "ref": branch })).await.map(drop)
            }
        }
    }
}

fn state(said: &Value) -> RunState {
    match said.as_str().unwrap_or_default() {
        "success" => RunState::Passed,
        "failed" => RunState::Failed,
        "canceled" | "canceling" => RunState::Cancelled,
        "skipped" => RunState::Skipped,
        "running" => RunState::Running,
        _ => RunState::Waiting,
    }
}

fn run(said: &Value) -> Option<Run> {
    Some(Run {
        id: said["id"].as_u64()?,
        workflow: said["name"].as_str().unwrap_or("Pipeline").to_owned(),
        // The list does not tell what the commit says.
        title: text(&said["sha"]).chars().take(8).collect(),
        branch: text(&said["ref"]),
        event: text(&said["source"]),
        state: state(&said["status"]),
        at: instant(&said["created_at"]),
        url: text(&said["web_url"]),
    })
}

fn job(said: &Value) -> Option<Job> {
    Some(Job {
        name: format!("{} / {}", said["stage"].as_str()?, said["name"].as_str()?),
        state: state(&said["status"]),
        url: text(&said["web_url"]),
        steps: Vec::new(),
    })
}
