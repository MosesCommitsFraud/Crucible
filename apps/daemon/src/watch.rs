//! Watched pull requests. How their checks end, what reviewers say and conflicts with their base go to the
//! thread's agent, each once, also while no window is open. A message waits while the agent works, like any other.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::Duration;

use crucible_proto::{CheckState, Pull, PullDetail, PullState, Reviewed, ThreadId, Time, Watching};
use tokio::time::Instant;

use crate::forge::{self, Reader, Seen};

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

/// So often remarks are told without a new commit. A bot that answers every answer would otherwise never end. What
/// comes after that waits for the next commit.
const ROUNDS: usize = 10;
/// Begins what is noted of a commit whose checks were seen running.
const RUNNING: &str = "running:";

/// How often the forge is asked about a watched pull request: every third round. A little less than that, since rounds
/// are not exact. Each time asks a server.
const WATCHED: Duration = Duration::from_secs(3 * 60 - 5);

/// When the forge was last asked about each watched pull request.
#[derive(Default)]
pub struct Rounds(HashMap<ThreadId, Instant>);

impl Rounds {
    /// Those of `watched` that are to be asked about now. One that is watched again is asked about at once.
    pub fn due(&mut self, watched: HashSet<ThreadId>, now: Instant) -> HashSet<ThreadId> {
        self.0.retain(|it, _| watched.contains(it));
        let rests = |it: &ThreadId| self.0.get(it).is_some_and(|at| now.duration_since(*at) < WATCHED);
        let due: HashSet<_> = watched.into_iter().filter(|it| !rests(it)).collect();
        self.0.extend(due.iter().map(|it| (*it, now)));
        due
    }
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
                    Some(url) => forge::log(folder, &url, Reader::Agent).await.ok(),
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
    let all = |state| !detail.checks.is_empty() && detail.checks.iter().all(|it| it.state == state);
    // Only news if they were seen running, and not if all was well before anybody watched.
    let ran = watching.told.iter().any(|it| it.starts_with(RUNNING));
    if detail.checks.iter().any(|it| it.state == CheckState::Pending) {
        let key = format!("{RUNNING}{}", pull.head);
        if !watching.told.contains(&key) {
            found.told.push(key);
        }
    } else if ran && all(CheckState::Passed) {
        let count = detail.checks.len();
        let said = format!("All checks of pull request #{number} have passed ({count}).");
        tell(&mut found, format!("passed:{}", pull.head), Telling::Said(said));
    }
    // The queue checks a commit of its own, so the checks here may all be fine.
    let dropped = detail.merge.as_ref().filter(|it| !it.queued).and_then(|it| it.dropped.as_ref());
    if let Some(dropped) = dropped.filter(|it| it.at > watching.since) {
        let why = Some(dropped.why.replace('_', " ")).filter(|it| !it.is_empty());
        let why = why.map(|it| format!(" ({it})")).unwrap_or_default();
        let said = format!(
            "Pull request #{number} has left the merge queue{why}. Find out why, and fix what kept it from being merged."
        );
        tell(&mut found, format!("queue:{}", dropped.id), Telling::Said(said));
    }
    let remarks: Vec<_> = detail
        .remarks
        .iter()
        .filter(|it| it.at > watching.since)
        .filter(|it| !it.body.trim().is_empty() || it.review == Some(Reviewed::Refused))
        // The agent answers in the name of the user, and need not hear that.
        .filter(|it| detail.me.is_empty() || !it.author.eq_ignore_ascii_case(&detail.me))
        .collect();
    let round = format!("remarks:{}:", pull.head);
    let rounds = watching.told.iter().filter(|it| it.starts_with(&round)).count();
    if let Some(last) = remarks.iter().map(|it| it.at).max().filter(|_| rounds < ROUNDS) {
        found.since = last;
        found.told.push(format!("{round}{rounds}"));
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
    use crucible_proto::{Check, Dropped, MergeBox, Remark};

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
    fn each_is_asked_about_every_three_minutes() {
        let (one, other) = (ThreadId::new(), ThreadId::new());
        let (begun, mut rounds) = (Instant::now(), Rounds::default());
        let mut at = |minute: u64, watched: &[ThreadId]| {
            let due = rounds.due(watched.iter().copied().collect(), begun + Duration::from_secs(60 * minute));
            (due.contains(&one), due.contains(&other))
        };
        assert_eq!(at(0, &[one]), (true, false));
        assert_eq!(at(1, &[one, other]), (false, true));
        assert_eq!(at(2, &[one, other]), (false, false));
        assert_eq!(at(3, &[one, other]), (true, false));
        assert_eq!(at(4, &[other]), (false, true));
        // Watched again.
        assert_eq!(at(5, &[one, other]), (true, false));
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
    fn passed_checks_are_told_once_if_they_were_seen_running() {
        let check = |state| Check { state, ..failed("Tests", None) };
        let with = |state| PullDetail { checks: vec![check(state)], ..PullDetail::default() };
        let (passed, running) = (with(CheckState::Passed), with(CheckState::Pending));
        let watching = Watching::default();
        assert!(decide(&watching, &pull("a1", false), Some(&passed)).1.is_empty(), "they had passed before");
        let (found, tellings) = decide(&watching, &pull("a1", false), Some(&running));
        assert!(tellings.is_empty());
        let watching = noted(watching, &found);
        let (found, tellings) = decide(&watching, &pull("a1", false), Some(&passed));
        assert!(matches!(&tellings[..], [Telling::Said(said)] if said.contains("#7")), "{tellings:?}");
        let watching = noted(watching, &found);
        assert!(decide(&watching, &pull("a1", false), Some(&passed)).1.is_empty());
        // The next commit may be through before anybody looks.
        assert_eq!(decide(&watching, &pull("b2", false), Some(&passed)).1.len(), 1);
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
    fn a_talk_with_a_bot_or_with_itself_ends() {
        let mut watching = Watching::default();
        let own =
            PullDetail { me: "Ana".into(), remarks: vec![remark(5, "Done", None)], ..Default::default() };
        assert!(decide(&watching, &pull("a1", false), Some(&own)).1.is_empty());
        let mut round = |at, head| {
            let detail = PullDetail { remarks: vec![remark(at, "And now?", None)], ..PullDetail::default() };
            let (found, tellings) = decide(&watching, &pull(head, false), Some(&detail));
            watching = noted(watching.clone(), &found);
            tellings.len()
        };
        assert_eq!((1..=12).map(|at| round(at, "a1")).sum::<usize>(), ROUNDS);
        assert_eq!(round(12, "b2"), 1);
    }

    #[test]
    fn leaving_the_merge_queue_is_told_once() {
        let left = |id: &str, at| {
            let dropped = Some(Dropped { id: id.into(), at, why: "failed_checks".into() });
            let merge = Some(Box::new(MergeBox { dropped, ..MergeBox::default() }));
            PullDetail { merge, ..PullDetail::default() }
        };
        let watching = Watching { since: 100, ..Watching::default() };
        assert!(
            decide(&watching, &pull("a1", false), Some(&left("a", 50))).1.is_empty(),
            "before it was watched"
        );
        let (found, tellings) = decide(&watching, &pull("a1", false), Some(&left("b", 150)));
        let [Telling::Said(said)] = &tellings[..] else { panic!("{tellings:?}") };
        assert!(said.contains("(failed checks)"), "{said}");
        let watching = noted(watching, &found);
        assert!(decide(&watching, &pull("a1", false), Some(&left("b", 150))).1.is_empty());
        assert_eq!(decide(&watching, &pull("a1", false), Some(&left("c", 160))).1.len(), 1);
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
