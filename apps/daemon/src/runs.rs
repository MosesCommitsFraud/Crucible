//! The runs of the workflows of GitHub Actions in a project's repository, read and started again through `gh`. Those of
//! other forges come from `crucible_forge`.

use std::path::Path;

use crucible_forge::Forge;
use crucible_proto::{Failure, FailureKind, Job, Run, RunAct, RunDetail, RunState};
use serde_json::Value;

use crate::forge::{act, ask, instant};

/// More than anybody scrolls through. The rest is on the forge.
const MOST: &str = "50";

pub async fn list(folder: &Path) -> Result<Vec<Run>, Failure> {
    if let Some(it) = Forge::of(folder).await {
        return it.runs().await;
    }
    let fields = "databaseId,displayTitle,workflowName,headBranch,event,status,conclusion,createdAt,url";
    let said = ask(folder, &["run", "list", "--limit", MOST, "--json", fields]).await?;
    Ok(said.as_array().map_or(&[][..], Vec::as_slice).iter().filter_map(read).collect())
}

fn read(said: &Value) -> Option<Run> {
    let text = |name: &str| said[name].as_str().unwrap_or_default().to_owned();
    Some(Run {
        id: said["databaseId"].as_u64()?,
        workflow: text("workflowName"),
        title: text("displayTitle"),
        branch: text("headBranch"),
        event: text("event"),
        state: state(said),
        at: said["createdAt"].as_str().and_then(instant),
        url: text("url"),
    })
}

/// How GitHub says that a run, a job or a step stands.
fn state(said: &Value) -> RunState {
    match (said["status"].as_str().unwrap_or_default(), said["conclusion"].as_str().unwrap_or_default()) {
        ("completed", "success" | "neutral") => RunState::Passed,
        ("completed", "cancelled") => RunState::Cancelled,
        ("completed", "skipped") => RunState::Skipped,
        ("completed", _) => RunState::Failed,
        ("in_progress", _) => RunState::Running,
        _ => RunState::Waiting,
    }
}

pub async fn detail(folder: &Path, run: u64) -> Result<RunDetail, Failure> {
    if let Some(it) = Forge::of(folder).await {
        return it.run(run).await;
    }
    let said = ask(folder, &["run", "view", &run.to_string(), "--json", "jobs"]).await?;
    Ok(read_detail(&said))
}

fn read_detail(said: &Value) -> RunDetail {
    let list = |it: &Value| it.as_array().map_or(&[][..], Vec::as_slice).to_vec();
    let jobs = list(&said["jobs"])
        .iter()
        .map(|job| Job {
            name: job["name"].as_str().unwrap_or_default().to_owned(),
            state: state(job),
            url: job["url"].as_str().filter(|it| it.starts_with("https://")).unwrap_or_default().to_owned(),
            steps: list(&job["steps"])
                .iter()
                .map(|step| (step["name"].as_str().unwrap_or_default().to_owned(), state(step)))
                .collect(),
        })
        .collect();
    RunDetail { jobs }
}

pub async fn act_on(folder: &Path, run: u64, how: RunAct) -> Result<(), Failure> {
    if let Some(it) = Forge::of(folder).await {
        return it.act_on_run(run, how).await;
    }
    let run = run.to_string();
    let arguments: Vec<&str> = match how {
        RunAct::RerunFailed => vec!["run", "rerun", &run, "--failed"],
        RunAct::Rerun => vec!["run", "rerun", &run],
        RunAct::Cancel => vec!["run", "cancel", &run],
    };
    act(folder, &arguments, "")
        .await
        .map_err(|error| Failure::new(FailureKind::Internal, format!("{error:#}")))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_run_is_read_with_how_it_stands() {
        let run = |id: u64, status: &str, conclusion: &str| {
            json!({ "databaseId": id, "workflowName": "CI", "displayTitle": "Fix it", "headBranch": "main",
                    "event": "push", "status": status, "conclusion": conclusion,
                    "createdAt": "1970-01-01T00:00:07Z", "url": "https://github.com/o/r/actions/runs/1" })
        };
        let said = json!([
            run(1, "completed", "failure"),
            run(2, "completed", "success"),
            run(3, "in_progress", ""),
            run(4, "queued", ""),
            run(5, "completed", "cancelled"),
            run(6, "completed", "timed_out"),
            { "workflowName": "no id" },
        ]);
        let read: Vec<Run> = said.as_array().unwrap().iter().filter_map(read).collect();
        let states: Vec<_> = read.iter().map(|it| (it.id, it.state)).collect();
        use RunState::*;
        assert_eq!(
            states,
            [(1, Failed), (2, Passed), (3, Running), (4, Waiting), (5, Cancelled), (6, Failed)]
        );
        assert_eq!(
            (read[0].workflow.as_str(), read[0].branch.as_str(), read[0].at),
            ("CI", "main", Some(7_000))
        );
    }

    #[test]
    fn the_jobs_of_a_run_hold_their_steps() {
        let said = json!({ "jobs": [
            { "name": "Tests", "status": "completed", "conclusion": "failure",
              "url": "https://github.com/o/r/actions/runs/1/job/2",
              "steps": [
                  { "name": "Checkout", "status": "completed", "conclusion": "success" },
                  { "name": "Test", "status": "completed", "conclusion": "failure" },
                  { "name": "Upload", "status": "completed", "conclusion": "skipped" },
              ] },
            { "name": "Rules", "status": "in_progress", "conclusion": "", "url": "javascript:alert(1)" },
        ] });
        let detail = read_detail(&said);
        assert_eq!(detail.jobs.len(), 2);
        assert_eq!(detail.jobs[0].url, "https://github.com/o/r/actions/runs/1/job/2");
        let steps: Vec<_> = detail.jobs[0].steps.iter().map(|it| it.1).collect();
        assert_eq!(steps, [RunState::Passed, RunState::Failed, RunState::Skipped]);
        assert_eq!((detail.jobs[1].state, detail.jobs[1].url.as_str()), (RunState::Running, ""));
    }
}
