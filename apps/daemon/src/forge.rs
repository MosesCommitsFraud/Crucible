//! What the forge knows about a branch, asked through its own program. Only GitHub, through `gh`, for now.
//!
//! `gh` brings its own sign-in, so Crucible keeps no token. Without the program, without a sign-in or without a pull
//! request the answer is the same: there is none to show.

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use crucible_proto::{Checks, Pull, PullState, Time};
use serde_json::Value;
use tokio::process::Command;

/// It asks a server, which may be slow, but not this slow.
const PATIENCE: Duration = Duration::from_secs(20);
const FIELDS: &str = "number,title,url,state,isDraft,statusCheckRollup,mergedAt,closedAt";

/// The pull request of the branch checked out in `folder`.
pub async fn pull(folder: &Path) -> Option<Pull> {
    let mut command = Command::new("gh");
    command
        .args(["pr", "view", "--json", FIELDS])
        .current_dir(folder)
        // It must never wait for an answer nobody gives.
        .env("GH_PROMPT_DISABLED", "1")
        .env("GH_NO_UPDATE_NOTIFIER", "1")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let output = tokio::time::timeout(PATIENCE, command.output()).await.ok()?.ok()?;
    if !output.status.success() {
        return None;
    }
    read(&serde_json::from_slice(&output.stdout).ok()?)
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
            "statusCheckRollup": [
                run("COMPLETED", "SUCCESS"), run("COMPLETED", "SKIPPED"), run("QUEUED", ""), run("IN_PROGRESS", ""),
                run("COMPLETED", "FAILURE"), run("COMPLETED", "CANCELLED"), status("SUCCESS"), status("PENDING"),
                status("ERROR"),
            ],
        });
        let pull = read(&said).unwrap();
        assert_eq!((pull.number, pull.title.as_str(), pull.state), (372, "Lay out", PullState::Open));
        assert_eq!(pull.checks, Checks { passed: 3, failed: 3, pending: 3 });
    }

    /// Asks GitHub about the branch this checkout is on, which only reads:
    /// `cargo test -p crucibled -- --ignored installed_gh`. Prints what it found, as that depends on the branch.
    #[tokio::test]
    #[ignore = "needs an installed and signed in gh and a branch with a pull request"]
    async fn the_installed_gh_reads_the_pull_request_of_this_branch() {
        let here = Path::new(env!("CARGO_MANIFEST_DIR"));
        let pull = pull(here).await.expect("this branch has a pull request");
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
