//! What the forge knows about a branch, asked through its own program. Only GitHub, through `gh`, for now.
//!
//! `gh` brings its own sign-in, so Crucible keeps no token. Without the program, without a sign-in or without a pull
//! request the answer is the same: there is none to show.

use std::path::Path;
use std::process::{Output, Stdio};
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use crucible_proto::{Checks, Merging, Pull, PullState, Time};
use serde_json::Value;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

/// It asks a server, which may be slow, but not this slow.
const PATIENCE: Duration = Duration::from_secs(20);
const FIELDS: &str = "number,title,url,state,isDraft,statusCheckRollup,mergedAt,closedAt,\
                      baseRefName,headRefOid,mergeable";

/// What is known about the pull request of a branch.
pub enum Seen {
    Pull(Pull),
    /// The forge says there is none, so one can be opened.
    Missing,
    /// Without the program, without a sign-in, or with a server that is not this forge's.
    Unknown,
}

/// The pull request of the branch checked out in `folder`.
pub async fn pull(folder: &Path) -> Seen {
    let Ok(output) = gh(folder, &["pr", "view", "--json", FIELDS], "").await else { return Seen::Unknown };
    if !output.status.success() {
        return missing(&String::from_utf8_lossy(&output.stderr));
    }
    serde_json::from_slice(&output.stdout).ok().and_then(|it| read(&it)).map_or(Seen::Unknown, Seen::Pull)
}

/// The program speaks English whatever the system speaks.
fn missing(said: &str) -> Seen {
    if said.contains("no pull requests found for branch") { Seen::Missing } else { Seen::Unknown }
}

/// Opens one for `branch`, which is on the server already.
pub async fn open(
    folder: &Path,
    branch: &str,
    onto: &str,
    title: &str,
    body: &str,
    draft: bool,
) -> Result<()> {
    let mut arguments =
        vec!["pr", "create", "--head", branch, "--base", onto, "--title", title, "--body-file", "-"];
    arguments.extend(draft.then_some("--draft"));
    act(folder, &arguments, body).await
}

pub async fn ready(folder: &Path, number: u64) -> Result<()> {
    act(folder, &["pr", "ready", &number.to_string()], "").await
}

/// Merges it only if `head` is still its last commit. The forge keeps that rule, so nothing comes in between.
pub async fn merge(folder: &Path, number: u64, head: &str, how: Merging) -> Result<()> {
    ensure!(!head.is_empty(), "the last commit of the pull request is not known");
    let Seen::Pull(pull) = pull(folder).await else { bail!("the pull request was not found") };
    ensure!(pull.number == number, "the branch has another pull request now");
    let arguments = merging(&pull, head, how);
    act(folder, &arguments.iter().map(String::as_str).collect::<Vec<_>>(), "").await
}

/// A squashed commit only has the title. Otherwise GitHub lists everybody who wrote one of its commits, agents too.
fn merging(pull: &Pull, head: &str, how: Merging) -> Vec<String> {
    let way = match how {
        Merging::Squash => "--squash",
        Merging::Merge => "--merge",
        Merging::Rebase => "--rebase",
    };
    let number = pull.number.to_string();
    let mut arguments: Vec<String> =
        ["pr", "merge", &number, way, "--match-head-commit", head].map(str::to_owned).into();
    if how == Merging::Squash {
        arguments.extend(["--subject".into(), format!("{} (#{number})", pull.title)]);
        arguments.extend(["--body".into(), String::new()]);
    }
    arguments
}

async fn act(folder: &Path, arguments: &[&str], input: &str) -> Result<()> {
    let output = gh(folder, arguments, input).await?;
    if !output.status.success() {
        let said = String::from_utf8_lossy(&output.stderr);
        bail!("gh: {}", said.trim());
    }
    Ok(())
}

async fn gh(folder: &Path, arguments: &[&str], input: &str) -> Result<Output> {
    let mut command = Command::new("gh");
    command
        .args(arguments)
        .current_dir(folder)
        // It must never wait for an answer nobody gives.
        .env("GH_PROMPT_DISABLED", "1")
        .env("GH_NO_UPDATE_NOTIFIER", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let mut child = command.spawn().context("gh")?;
    let mut writer = child.stdin.take().context("gh takes no input")?;
    let answer = async {
        // One that does not read it says why in its answer.
        let _ = writer.write_all(input.as_bytes()).await;
        drop(writer);
        child.wait_with_output().await
    };
    Ok(tokio::time::timeout(PATIENCE, answer).await.context("gh did not answer")??)
}

fn read(said: &Value) -> Option<Pull> {
    let state = match (said["state"].as_str()?, said["isDraft"].as_bool().unwrap_or(false)) {
        ("MERGED", _) => PullState::Merged,
        ("CLOSED", _) => PullState::Closed,
        (_, true) => PullState::Draft,
        _ => PullState::Open,
    };
    Some(Pull {
        number: said["number"].as_u64()?,
        title: said["title"].as_str().unwrap_or_default().to_owned(),
        url: said["url"].as_str()?.to_owned(),
        state,
        checks: checks(said["statusCheckRollup"].as_array().map_or(&[], Vec::as_slice)),
        ended: ["mergedAt", "closedAt"].into_iter().find_map(|it| said[it].as_str().and_then(instant)),
        base: said["baseRefName"].as_str().unwrap_or_default().to_owned(),
        head: said["headRefOid"].as_str().unwrap_or_default().to_owned(),
        conflicts: said["mergeable"].as_str() == Some("CONFLICTING"),
    })
}

/// A moment as GitHub writes it, `2026-12-20T09:03:12Z`, in milliseconds since 1970.
fn instant(said: &str) -> Option<Time> {
    let said = said.strip_suffix('Z')?;
    let (day, time) = said.split_once('T')?;
    let mut day = day.split('-').map(str::parse::<i64>);
    let (year, month, date) = (day.next()?.ok()?, day.next()?.ok()?, day.next()?.ok()?);
    let mut time = time.split(':');
    let (hour, minute) = (time.next()?.parse::<i64>().ok()?, time.next()?.parse::<i64>().ok()?);
    let second = time.next()?.split('.').next()?.parse::<i64>().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&date) {
        return None;
    }
    // Days since 1970 of a date in the Gregorian calendar, after Howard Hinnant's `days_from_civil`.
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year - era * 400;
    let of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + date - 1;
    let of_era = of_era * 365 + of_era / 4 - of_era / 100 + of_year;
    let days = era * 146_097 + of_era - 719_468;
    let seconds = days * 86_400 + hour * 3600 + minute * 60 + second;
    Time::try_from(seconds * 1000).ok()
}

/// A check run says how it ended once it is done; a status of a commit says only its state.
fn checks(all: &[Value]) -> Checks {
    let mut checks = Checks::default();
    for it in all {
        let said = match it["conclusion"].as_str().filter(|it| !it.is_empty()) {
            Some(conclusion) => conclusion,
            None if it["status"].as_str().is_some_and(|it| it != "COMPLETED") => "PENDING",
            None => it["state"].as_str().unwrap_or("PENDING"),
        };
        match said {
            "SUCCESS" | "NEUTRAL" | "SKIPPED" => checks.passed += 1,
            "PENDING" | "EXPECTED" | "QUEUED" | "IN_PROGRESS" => checks.pending += 1,
            _ => checks.failed += 1,
        }
    }
    checks
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_pull_request_is_read_with_how_its_checks_went() {
        let run = |status: &str, conclusion: &str| json!({ "__typename": "CheckRun", "status": status, "conclusion": conclusion, "name": "a" });
        let status = |state: &str| json!({ "__typename": "StatusContext", "state": state, "context": "b" });
        let said = json!({
            "number": 372, "title": "Lay out", "url": "https://example.org/pull/372", "state": "OPEN", "isDraft": false,
            "baseRefName": "main", "headRefOid": "c0ffee", "mergeable": "CONFLICTING",
            "statusCheckRollup": [
                run("COMPLETED", "SUCCESS"), run("COMPLETED", "SKIPPED"), run("QUEUED", ""), run("IN_PROGRESS", ""),
                run("COMPLETED", "FAILURE"), run("COMPLETED", "CANCELLED"), status("SUCCESS"), status("PENDING"),
                status("ERROR"),
            ],
        });
        let pull = read(&said).unwrap();
        assert_eq!((pull.number, pull.title.as_str(), pull.state), (372, "Lay out", PullState::Open));
        assert_eq!(pull.checks, Checks { passed: 3, failed: 3, pending: 3 });
        assert_eq!((pull.base.as_str(), pull.head.as_str(), pull.conflicts), ("main", "c0ffee", true));

        let squash = merging(&pull, "c0ffee", Merging::Squash).join("|");
        assert_eq!(
            squash,
            "pr|merge|372|--squash|--match-head-commit|c0ffee|--subject|Lay out (#372)|--body|"
        );
        let rebase = merging(&pull, "c0ffee", Merging::Rebase).join("|");
        assert_eq!(rebase, "pr|merge|372|--rebase|--match-head-commit|c0ffee");
    }

    #[test]
    fn only_a_branch_the_forge_knows_about_is_without_one() {
        let none = "no pull requests found for branch \"fix/logger\"";
        assert!(matches!(missing(none), Seen::Missing));
        let foreign = "none of the git remotes configured for this repository point to a known GitHub host.";
        assert!(matches!(missing(foreign), Seen::Unknown));
        assert!(matches!(
            missing("To get started with GitHub CLI, please run:  gh auth login"),
            Seen::Unknown
        ));
    }

    /// Asks GitHub about the branch this checkout is on, which only reads:
    /// `cargo test -p crucibled -- --ignored installed_gh`. Prints what it found, as that depends on the branch.
    #[tokio::test]
    #[ignore = "needs an installed and signed in gh and a branch with a pull request"]
    async fn the_installed_gh_reads_the_pull_request_of_this_branch() {
        let here = Path::new(env!("CARGO_MANIFEST_DIR"));
        let Seen::Pull(pull) = pull(here).await else { panic!("this branch has a pull request") };
        println!("{pull:?}");
        assert!(pull.url.contains(&format!("/pull/{}", pull.number)));
    }

    #[test]
    fn a_draft_is_one_until_it_is_merged_or_closed() {
        let state = |state: &str, draft: bool| {
            let said = json!({ "number": 1, "url": "u", "state": state, "isDraft": draft });
            read(&said).map(|it| (it.state, it.checks))
        };
        assert_eq!(state("OPEN", true), Some((PullState::Draft, Checks::default())));
        assert_eq!(state("MERGED", true).unwrap().0, PullState::Merged);
        assert_eq!(state("CLOSED", false).unwrap().0, PullState::Closed);
        assert_eq!(read(&json!({ "message": "no pull requests found" })), None);
    }

    #[test]
    fn when_it_was_merged_is_read_as_github_writes_it() {
        assert_eq!(instant("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(instant("2000-03-01T00:00:01Z"), Some(951_868_801_000));
        assert_eq!(instant("2026-12-20T09:03:12Z"), Some(1_797_757_392_000));
        assert_eq!(instant("2024-02-29T23:59:59.5Z"), Some(1_709_251_199_000));
        assert_eq!(instant("2026-12-20T09:03:12+01:00"), None);
        assert_eq!(instant(""), None);
        let said = json!({ "number": 1, "url": "u", "state": "MERGED", "mergedAt": "1970-01-01T00:00:01Z",
            "closedAt": "1970-01-01T00:00:02Z" });
        assert_eq!(read(&said).unwrap().ended, Some(1000));
        let open = json!({ "number": 1, "url": "u", "state": "OPEN", "mergedAt": null, "closedAt": null });
        assert_eq!(read(&open).unwrap().ended, None);
    }
}
