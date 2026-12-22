//! Pipelines, which are called runs here. Their steps are the jobs.

use crucible_proto::{Failure, Job, Reason, Run, RunAct, RunDetail, RunState};
use serde_json::{Value, json};

use super::Bitbucket;
use crate::read::{instant, list, log, part, text};
use crate::run::Trouble;
use crate::web::{self, Asked};

impl Bitbucket {
    pub async fn runs(&self) -> Result<Vec<Run>, Failure> {
        let said = self
            .ask(&self.at("pipelines/?sort=-created_on&pagelen=50&fields=%2Bvalues.target.commit.message"))
            .await?;
        Ok(list(&said["values"]).iter().filter_map(|it| self.read_run(it)).collect())
    }

    fn read_run(&self, said: &Value) -> Option<Run> {
        let id = said["build_number"].as_u64()?;
        let target = &said["target"];
        let message = target["commit"]["message"].as_str().and_then(|it| it.lines().next());
        let selector = &target["selector"];
        Some(Run {
            id,
            // A pipeline has no name but that of what starts it.
            workflow: selector["pattern"]
                .as_str()
                .or(selector["type"].as_str())
                .unwrap_or("pipeline")
                .to_owned(),
            title: message.map_or_else(|| format!("#{id}"), str::to_owned),
            branch: text(if target["ref_name"].is_string() {
                &target["ref_name"]
            } else {
                &target["source"]
            }),
            event: text(&said["trigger"]["name"]).to_lowercase(),
            state: state(&said["state"]),
            at: instant(&said["created_on"]),
            url: self.page(&format!("pipelines/results/{id}")),
        })
    }

    /// Its steps go by the long name of the pipeline, not by its number.
    async fn steps(&self, run: u64) -> Result<(String, Vec<Value>), Failure> {
        let pipeline = self.ask(&self.at(&format!("pipelines/{run}"))).await?;
        let path = self.at(&format!("pipelines/{}", part(&text(&pipeline["uuid"]))));
        let steps = self.all(&format!("{path}/steps")).await?;
        Ok((path, steps))
    }

    pub async fn run(&self, run: u64) -> Result<RunDetail, Failure> {
        let (_, steps) = self.steps(run).await?;
        let page = self.page(&format!("pipelines/results/{run}/steps"));
        let job = |step: &Value| Job {
            name: step["name"].as_str().unwrap_or("Step").to_owned(),
            state: state(&step["state"]),
            url: format!("{page}/{}", part(&text(&step["uuid"]))),
            steps: Vec::new(),
        };
        Ok(RunDetail { jobs: steps.iter().map(job).collect() })
    }

    pub async fn act_on_run(&self, run: u64, act: RunAct) -> Result<(), Failure> {
        let pipeline = self.ask(&self.at(&format!("pipelines/{run}"))).await?;
        match act {
            RunAct::Cancel => {
                let path = self.at(&format!("pipelines/{}/stopPipeline", part(&text(&pipeline["uuid"]))));
                self.say("POST", &path, None).await.map(drop)
            }
            RunAct::Rerun => {
                // What a person typed in when starting it is not told.
                if pipeline["has_variables"] == true {
                    return Err(Reason::NotOffered.into());
                }
                let asked = json!({ "target": again(&pipeline["target"]).ok_or(Reason::NotOffered)? });
                self.send("POST", &self.at("pipelines/"), &asked).await.map(drop)
            }
            RunAct::RerunFailed => Err(Reason::NotOffered.into()),
        }
    }

    /// The failed steps of the pipeline or the one step at this address, or all of them if none failed.
    pub async fn log(&self, url: &str) -> Result<String, Failure> {
        let missing = || Failure::from(Reason::NoLog);
        // A check links to it with the page around it, and in more than one way.
        let rest = url.strip_prefix(&self.page("")).ok_or_else(missing)?;
        let rest = rest
            .strip_prefix("addon/pipelines/home#!/")
            .or(rest.strip_prefix("pipelines/"))
            .ok_or_else(missing)?;
        let mut parts = rest.strip_prefix("results/").ok_or_else(missing)?.split(['/', '?', '#']);
        let run = parts.next().and_then(|it| it.parse().ok()).ok_or_else(missing)?;
        let step = parts.next().filter(|it| *it == "steps").and_then(|_| parts.next());
        let (path, steps) = self.steps(run).await?;
        let id = |it: &Value| part(&text(&it["uuid"]));
        let ran = |it: &&Value| !matches!(state(&it["state"]), RunState::Waiting | RunState::Skipped);
        let steps: Vec<&Value> =
            steps.iter().filter(|it| step.is_none_or(|step| step == id(it))).filter(ran).collect();
        let failed: Vec<&Value> =
            steps.iter().filter(|it| state(&it["state"]) == RunState::Failed).copied().collect();
        let mut said = String::new();
        for it in if failed.is_empty() { steps } else { failed } {
            said.push_str(self.log_of(&format!("{path}/steps/{}/log", id(it))).await?.trim_end());
            said.push('\n');
        }
        Ok(log(&said))
    }

    /// A finished one is with another server, which is asked without the token.
    async fn log_of(&self, path: &str) -> Result<String, Failure> {
        let answer = self.say("GET", path, None).await?;
        let Some(url) = answer.leads else { return Ok(answer.text) };
        let away = web::send(Asked { method: "GET", url: &url, headers: &[], body: None }).await;
        match away {
            Ok(answer) if answer.status == 200 => Ok(answer.text),
            Ok(_) | Err(Trouble::Missing | Trouble::Failed(_)) => Err(Reason::NoLog.into()),
        }
    }
}

/// The same commit once more, as a new pipeline wants it said.
fn again(target: &Value) -> Option<Value> {
    let selector = &target["selector"];
    let commit = json!({ "type": "commit", "hash": target["commit"]["hash"].as_str()? });
    match target["type"].as_str()? {
        "pipeline_ref_target" => {
            let mut again = json!({
                "type": "pipeline_ref_target", "ref_type": target["ref_type"], "ref_name": target["ref_name"],
                "commit": commit,
            });
            // All others follow from the branch or the tag.
            if selector["type"] == "custom" {
                again["selector"] = json!({ "type": "custom", "pattern": selector["pattern"] });
            }
            Some(again)
        }
        "pipeline_pullrequest_target" => Some(json!({
            "type": "pipeline_pullrequest_target", "source": target["source"],
            "destination": target["destination"], "commit": commit,
            "destination_commit": { "hash": target["destination_commit"]["hash"] },
            "pullrequest": { "id": target["pullrequest"]["id"].as_u64()?.to_string() },
            "selector": { "type": selector["type"], "pattern": selector["pattern"] },
        })),
        _ => None,
    }
}

/// How something ended is told apart from that it did.
fn state(said: &Value) -> RunState {
    match said["name"].as_str().unwrap_or_default() {
        "COMPLETED" => match said["result"]["name"].as_str().unwrap_or_default() {
            "SUCCESSFUL" => RunState::Passed,
            "FAILED" | "ERROR" => RunState::Failed,
            "NOT_RUN" | "SKIPPED" => RunState::Skipped,
            _ => RunState::Cancelled,
        },
        "IN_PROGRESS" => RunState::Running,
        _ => RunState::Waiting,
    }
}
