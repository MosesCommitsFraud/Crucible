//! Builds, which are called runs here.

use crucible_proto::{Failure, Job, Reason, Run, RunAct, RunDetail, RunState};
use serde_json::{Value, json};

use super::Azure;
use crate::read::{instant, log, text};

impl Azure {
    pub async fn runs(&self) -> Result<Vec<Run>, Failure> {
        let repository = text(&self.ask(&self.git("")).await?["id"]);
        let wanted =
            format!("repositoryId={repository}&repositoryType=TfsGit&queryOrder=queueTimeDescending&$top=50");
        let said = self.all(&self.at(&format!("build/builds?{wanted}"))).await?;
        Ok(said.iter().filter_map(|it| self.read_build(it)).collect())
    }

    fn build(&self, run: u64, rest: &str) -> String {
        self.at(&format!("build/builds/{run}{rest}"))
    }

    fn read_build(&self, said: &Value) -> Option<Run> {
        let id = said["id"].as_u64()?;
        let branch = text(&said["sourceBranch"]);
        let why = &said["triggerInfo"];
        let message =
            why["ci.message"].as_str().and_then(|it| it.lines().next()).or(why["pr.title"].as_str());
        Some(Run {
            id,
            workflow: text(&said["definition"]["name"]),
            title: message.or(said["buildNumber"].as_str()).unwrap_or_default().to_owned(),
            branch: branch.strip_prefix("refs/heads/").unwrap_or(&branch).to_owned(),
            event: text(&said["reason"]),
            state: state(said, "status"),
            at: instant(&said["queueTime"]),
            url: self.page(&format!("_build/results?buildId={id}")),
        })
    }

    /// Everything a build consists of, from its stages down to its steps, in the order of the steps in a job.
    async fn records(&self, run: u64) -> Result<Vec<Value>, Failure> {
        let mut said = self.ask(&self.build(run, "/timeline")).await?;
        let Value::Array(mut all) = said["records"].take() else { return Ok(Vec::new()) };
        all.sort_by_key(|it| it["order"].as_u64());
        Ok(all)
    }

    pub async fn run(&self, run: u64) -> Result<RunDetail, Failure> {
        let records = self.records(run).await?;
        let page = self.page(&format!("_build/results?buildId={run}&view=logs"));
        let job = |job: &Value| {
            let steps = records.iter().filter(|it| it["type"] == "Task" && it["parentId"] == job["id"]);
            Job {
                name: text(&job["name"]),
                state: state(job, "state"),
                url: job["id"].as_str().map_or_else(|| page.clone(), |id| format!("{page}&j={id}")),
                steps: steps.map(|it| (text(&it["name"]), state(it, "state"))).collect(),
            }
        };
        let mut jobs: Vec<&Value> = records.iter().filter(|it| it["type"] == "Job").collect();
        // Those that wait still come last.
        jobs.sort_by_key(|it| instant(&it["startTime"]).unwrap_or(u64::MAX));
        Ok(RunDetail { jobs: jobs.into_iter().map(job).collect() })
    }

    pub async fn act_on_run(&self, run: u64, act: RunAct) -> Result<(), Failure> {
        let path = self.build(run, "");
        match act {
            RunAct::Cancel => self.send("PATCH", &path, &json!({ "status": "cancelling" })).await,
            RunAct::RerunFailed => self.send("PATCH", &format!("{path}?retry=true"), &json!({})).await,
            RunAct::Rerun => {
                let said = self.ask(&path).await?;
                let asked = json!({
                    "definition": { "id": said["definition"]["id"] },
                    "sourceBranch": said["sourceBranch"], "sourceVersion": said["sourceVersion"],
                });
                self.send("POST", &self.at("build/builds"), &asked).await
            }
        }
        .map(drop)
    }

    /// The failed steps of the build or of the job at this address, or all of them if none failed.
    pub async fn log(&self, url: &str) -> Result<String, Failure> {
        let missing = || Failure::from(Reason::NoLog);
        let rest = url.strip_prefix(&self.page("_build/results?")).ok_or_else(missing)?;
        let named = |name: &str| rest.split('&').find_map(|it| it.strip_prefix(name));
        let run = named("buildId=").and_then(|it| it.parse().ok()).ok_or_else(missing)?;
        let job = named("j=");
        let records = self.records(run).await?;
        let of_it = |it: &&Value| job.is_none_or(|job| it["parentId"] == job);
        let steps = records.iter().filter(|it| it["type"] == "Task" && it["log"]["id"].is_u64());
        let steps: Vec<&Value> = steps.filter(of_it).collect();
        let failed: Vec<&Value> = steps.iter().filter(|it| it["result"] == "failed").copied().collect();
        let mut said = String::new();
        for it in if failed.is_empty() { steps } else { failed } {
            let id = it["log"]["id"].as_u64().unwrap_or_default();
            let path = self.build(run, &format!("/logs/{id}"));
            for line in self.answer("GET", &path, None, "text/plain").await?.lines() {
                said.push_str(untimed(line));
                said.push('\n');
            }
        }
        Ok(log(&said))
    }
}

/// A line of a log without the time in front of it.
fn untimed(line: &str) -> &str {
    let timed = |it: &(&str, &str)| instant(&it.0.into()).is_some();
    line.split_once(' ').filter(timed).map_or(line, |it| it.1)
}

/// How something ended is told apart from that it did.
fn state(said: &Value, field: &str) -> RunState {
    match said[field].as_str().unwrap_or_default() {
        "completed" => match said["result"].as_str().unwrap_or_default() {
            "succeeded" | "partiallySucceeded" | "succeededWithIssues" => RunState::Passed,
            "canceled" | "abandoned" => RunState::Cancelled,
            "skipped" => RunState::Skipped,
            _ => RunState::Failed,
        },
        "inProgress" | "cancelling" => RunState::Running,
        _ => RunState::Waiting,
    }
}
