//! Watched pull requests. What fails in their checks, what reviewers say and conflicts with their base go to the
//! thread's agent, each once, also while no window is open. A message waits while the agent works, like any other.

use std::path::Path;

use crucible_proto::{CheckState, Pull, PullDetail, PullState, Reviewed, Time, Watching};

use crate::forge::{self, Seen};

/// What a look at a watched pull request found to tell.
#[derive(Debug, Default, PartialEq)]
pub struct Found {
    /// The keys of what is told, so that it is told only once.
    pub told: Vec<String>,
    /// Remarks up to then are told.
    pub since: Time,
    pub said: Vec<String>,
}

/// One thing to tell. A failed check is told with its log, which is read afterwards.
#[derive(Debug, PartialEq)]
enum Telling {
    Said(String),
    Check { name: String, url: Option<String> },
}

/// Asks the forge about the pull request of the branch in `folder`.
pub async fn look(folder: &Path, watching: &Watching) -> Option<Found> {
    let Seen::Pull(pull) = forge::pull(folder).await else { return None };
    if !matches!(pull.state, PullState::Open | PullState::Draft) {
        return None;
    }
    let detail = forge::detail(folder, pull.number).await.ok();
    let (mut found, tellings) = decide(watching, &pull, detail.as_ref());
    for telling in tellings {
        let said = match telling {
            Telling::Said(said) => said,
            Telling::Check { name, url } => {
                let log = match url {
                    Some(url) => forge::log(folder, &url).await.ok(),
                    None => None,
                };
                fix(&name, pull.number, log.as_deref())
            }
        };
        found.said.push(said);
    }
    (!found.told.is_empty() || found.since > watching.since).then_some(found)
}

/// What is new since the last look, without asking anybody.
fn decide(watching: &Watching, pull: &Pull, detail: Option<&PullDetail>) -> (Found, Vec<Telling>) {
    let mut found = Found { since: watching.since, ..Found::default() };
    let mut tellings = Vec::new();
    let mut tell = |found: &mut Found, key: String, telling: Telling| {
        if !watching.told.contains(&key) && !found.told.contains(&key) {
            found.told.push(key);
            tellings.push(telling);
        }
    };
    let number = pull.number;
    if pull.conflicts {
        let said = format!(
            "Pull request #{number} has conflicts with {}. Bring the branch up to date with it and resolve them.",
            pull.base
        );
        tell(&mut found, format!("conflicts:{}", pull.head), Telling::Said(said));
    }
    let Some(detail) = detail else { return (found, tellings) };
    for check in detail.checks.iter().filter(|it| it.state == CheckState::Failed) {
        let telling = Telling::Check { name: check.name.clone(), url: check.url.clone() };
        tell(&mut found, format!("check:{}:{}", check.name, pull.head), telling);
    }
    let remarks: Vec<_> = detail
        .remarks
        .iter()
        .filter(|it| it.at > watching.since)
        .filter(|it| !it.body.trim().is_empty() || it.review == Some(Reviewed::Refused))
        .collect();
    if let Some(last) = remarks.iter().map(|it| it.at).max() {
        found.since = last;
        let lines = remarks.iter().map(|it| {
            let body =
                if it.body.trim().is_empty() { "Wants changes before it is merged." } else { it.body.trim() };
            let place = it.on.as_ref().map(|(path, line)| format!(" (`{path}`:{line})")).unwrap_or_default();
            format!("**{}**{place}:\n\n{body}", it.author)
        });
        let lines: Vec<_> = lines.collect();
        tellings.push(Telling::Said(format!(
            "New comments on pull request #{number}. Go through them and change what is needed:\n\n{}",
            lines.join("\n\n---\n\n")
        )));
    }
    (found, tellings)
}

/// What the agent is asked about a failed check, with its log where there is one.
fn fix(check: &str, number: u64, log: Option<&str>) -> String {
    let asked =
        format!("The check “{check}” of pull request #{number} fails. Find the cause in the log and fix it.");
    match log {
        Some(log) => format!("{asked}\n\n```text\n{}\n```\n", log.trim_end()),
        None => asked,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crucible_proto::{Check, Remark};

    fn pull(head: &str, conflicts: bool) -> Pull {
        let mut pull: Pull = serde_json::from_value(serde_json::json!({
            "number": 7, "title": "x", "url": "u", "state": "Open", "base": "main", "head": head,
        }))
        .unwrap();
        pull.conflicts = conflicts;
        pull
    }

    fn failed(name: &str, url: Option<&str>) -> Check {
        Check { name: name.into(), state: CheckState::Failed, url: url.map(Into::into), exact: None }
    }

    fn remark(at: Time, body: &str, review: Option<Reviewed>) -> Remark {
        Remark { author: "ana".into(), at, body: body.into(), review, ..Remark::default() }
    }

    /// What it would note, as the next look would see it.
    fn noted(mut watching: Watching, found: &Found) -> Watching {
        watching.told.extend(found.told.iter().cloned());
        watching.since = found.since;
        watching
    }

    #[test]
    fn a_failed_check_is_told_once_for_each_commit() {
        let watching = Watching { since: 100, ..Watching::default() };
        let detail = PullDetail { checks: vec![failed("Tests", Some("log-1"))], ..PullDetail::default() };
        let (found, tellings) = decide(&watching, &pull("a1", false), Some(&detail));
        assert_eq!(tellings, [Telling::Check { name: "Tests".into(), url: Some("log-1".into()) }]);
        let watching = noted(watching, &found);
        assert!(decide(&watching, &pull("a1", false), Some(&detail)).1.is_empty());
        // A new commit that fails again is told again.
        assert_eq!(decide(&watching, &pull("b2", false), Some(&detail)).1.len(), 1);
        let said = fix("Tests", 7, Some("error: boom\n"));
        assert!(
            said.contains("“Tests”") && said.contains("#7") && said.ends_with("```text\nerror: boom\n```\n")
        );
    }

    #[test]
    fn remarks_since_watching_began_are_told_together_once() {
        let watching = Watching { since: 100, ..Watching::default() };
        let remarks = vec![
            remark(50, "From before", None),
            remark(150, "Please rename it", None),
            Remark { on: Some(("src/a.rs".into(), 12)), ..remark(155, "Not here", None) },
            remark(160, "", Some(Reviewed::Refused)),
            remark(170, "", Some(Reviewed::Approved)),
        ];
        let detail = PullDetail { remarks, ..PullDetail::default() };
        let (found, tellings) = decide(&watching, &pull("a1", false), Some(&detail));
        let [Telling::Said(said)] = &tellings[..] else { panic!("{tellings:?}") };
        assert!(said.contains("Please rename it") && said.contains("Wants changes"), "{said}");
        assert!(said.contains("(`src/a.rs`:12)") && !said.contains("From before"), "{said}");
        assert_eq!(found.since, 160);
        assert!(decide(&noted(watching, &found), &pull("a1", false), Some(&detail)).1.is_empty());
    }

    #[test]
    fn conflicts_are_told_once_for_each_commit() {
        let watching = Watching::default();
        let (found, tellings) = decide(&watching, &pull("a1", true), None);
        let [Telling::Said(said)] = &tellings[..] else { panic!("{tellings:?}") };
        assert!(said.contains("#7") && said.contains("main"), "{said}");
        assert!(decide(&noted(watching, &found), &pull("a1", true), None).1.is_empty());
    }
}
