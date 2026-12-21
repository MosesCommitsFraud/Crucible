//! Threads whose pull request is watched. What fails in its checks, what reviewers say and conflicts with its base
//! go to the thread's agent, each once. A message waits while the agent works, like any other.

use std::collections::BTreeSet;

use crucible_kit::Texts;
use crucible_proto::{
    CheckState, Command, Delivery, Failure, ProjectId, Pull, PullDetail, PullState, Reviewed, ThreadId, Time,
};
use serde::{Deserialize, Serialize};

use crate::app::App;

/// How often a watched pull request is asked about. Each time asks a server.
pub const AGAIN: Time = 3 * 60_000;

/// What is known of one watched thread.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Watch {
    /// What its agent was told already, such as `check:<name>:<commit>`.
    pub told: BTreeSet<String>,
    /// Remarks from before were there when watching began, or were told.
    pub since: Time,
    /// The pull request as last seen: its number and last commit.
    #[serde(skip)]
    pub pull: Option<(u64, String)>,
    /// Logs that were asked for, by their address, with the name of their check.
    #[serde(skip)]
    pub logs: Vec<(String, String)>,
}

impl Watch {
    pub fn new(since: Time) -> Self {
        Self { since, ..Self::default() }
    }

    /// Takes in the pull request of the thread's branch. Says what is to be told, and whether its checks and
    /// remarks are to be asked for.
    pub fn pulled(&mut self, pull: Option<&Pull>, texts: &Texts) -> (Vec<String>, bool) {
        let Some(pull) = pull.filter(|it| matches!(it.state, PullState::Open | PullState::Draft)) else {
            self.pull = None;
            return (Vec::new(), false);
        };
        self.pull = Some((pull.number, pull.head.clone()));
        let mut said = Vec::new();
        if pull.conflicts && self.told.insert(format!("conflicts:{}", pull.head)) {
            let number = pull.number.to_string();
            said.push(texts.watch_conflicts.replacen("{}", &number, 1).replacen("{}", &pull.base, 1));
        }
        (said, true)
    }

    /// Takes in checks and remarks. Says what is to be told now, and the logs to ask for first.
    pub fn detailed(
        &mut self,
        number: u64,
        detail: &PullDetail,
        texts: &Texts,
    ) -> (Vec<String>, Vec<String>) {
        let Some(head) = self.pull.as_ref().filter(|it| it.0 == number).map(|it| it.1.clone()) else {
            return (Vec::new(), Vec::new());
        };
        let (mut said, mut asked) = (Vec::new(), Vec::new());
        for check in detail.checks.iter().filter(|it| it.state == CheckState::Failed) {
            if !self.told.insert(format!("check:{}:{head}", check.name)) {
                continue;
            }
            match &check.url {
                Some(url) => {
                    self.logs.push((url.clone(), check.name.clone()));
                    asked.push(url.clone());
                }
                None => said.push(fix(texts, &check.name, number, None)),
            }
        }
        let since = self.since;
        let remarks: Vec<_> = detail
            .remarks
            .iter()
            .filter(|it| it.at > since)
            .filter(|it| !it.body.trim().is_empty() || it.review == Some(Reviewed::Refused))
            .collect();
        if let Some(last) = remarks.iter().map(|it| it.at).max() {
            self.since = last;
            let lines = remarks.iter().map(|it| {
                let body =
                    if it.body.trim().is_empty() { texts.watch_changes_wanted } else { it.body.trim() };
                let place = it.on.as_ref().map(|(path, line)| format!(" (`{path}`:{line})"));
                format!("**{}**{}:\n\n{body}", it.author, place.unwrap_or_default())
            });
            let lead = texts.watch_remarks.replacen("{}", &number.to_string(), 1);
            said.push(format!("{lead}\n\n{}", lines.collect::<Vec<_>>().join("\n\n---\n\n")));
        }
        (said, asked)
    }

    /// Takes in a log it asked for. Says what is to be told, if it waited for it.
    pub fn logged(&mut self, url: &str, log: &Result<String, Failure>, texts: &Texts) -> Option<String> {
        let at = self.logs.iter().position(|it| it.0 == url)?;
        let (_, name) = self.logs.remove(at);
        let number = self.pull.as_ref().map_or(0, |it| it.0);
        Some(fix(texts, &name, number, log.as_ref().ok().map(String::as_str)))
    }
}

impl App {
    /// The language of the interface, which messages to the agent are written in too.
    fn words(&self) -> &'static Texts {
        self.settings.texts(rune::system_languages().first().map(String::as_str))
    }

    pub fn watches(&self, thread: ThreadId) -> bool {
        self.watched.contains_key(&thread)
    }

    /// Starts or stops watching. What was said before it started is not told.
    pub fn toggle_watch(&mut self, thread: ThreadId) {
        if self.watched.remove(&thread).is_none() {
            self.watched.insert(thread, Watch::new((self.clock)()));
            if let Some(link) = &self.link {
                link.pull(thread);
            }
        }
        self.save();
    }

    /// Asks again about every watched thread now and then.
    pub fn recall_watched(&mut self, now: Time) {
        if self.watching_asked.is_some_and(|it| now.saturating_sub(it) < AGAIN) {
            return;
        }
        self.watching_asked = Some(now);
        // A thread that went away is watched no more.
        self.watched.retain(|thread, _| self.state.threads.contains_key(thread));
        if let Some(link) = &self.link {
            self.watched.keys().for_each(|it| link.pull(*it));
        }
    }

    /// What the forge said of a thread's pull request.
    pub fn watch_pull(&mut self, thread: ThreadId, pull: Option<&Pull>) {
        let texts = self.words();
        let project = self.state.threads.get(&thread).and_then(|it| it.project);
        let (Some(watch), Some(project)) = (self.watched.get_mut(&thread), project) else { return };
        let (said, ask) = watch.pulled(pull, texts);
        if let (true, Some(pull), Some(link)) = (ask, pull, &self.link) {
            link.pull_detail(project, pull.number);
        }
        self.send_all(thread, said);
    }

    /// Checks and remarks of a pull request, for every watched thread of its project.
    pub fn watch_detail(&mut self, project: ProjectId, number: u64, result: &Result<PullDetail, Failure>) {
        let Ok(detail) = result else { return };
        let texts = self.words();
        let threads: Vec<ThreadId> = self.watched.keys().copied().collect();
        for thread in threads {
            if self.state.threads.get(&thread).and_then(|it| it.project) != Some(project) {
                continue;
            }
            let Some(watch) = self.watched.get_mut(&thread) else { continue };
            let (said, asked) = watch.detailed(number, detail, texts);
            if let Some(link) = &self.link {
                asked.into_iter().for_each(|url| link.check_log(project, url));
            }
            self.send_all(thread, said);
        }
    }

    /// The log of a failed check that a watched thread waits for.
    pub fn watch_log(&mut self, url: &str, log: &Result<String, Failure>) {
        let texts = self.words();
        let said: Vec<(ThreadId, String)> = self
            .watched
            .iter_mut()
            .filter_map(|(thread, watch)| Some((*thread, watch.logged(url, log, texts)?)))
            .collect();
        for (thread, text) in said {
            self.send_all(thread, vec![text]);
        }
    }

    fn send_all(&mut self, thread: ThreadId, said: Vec<String>) {
        if said.is_empty() {
            return;
        }
        for text in said {
            self.run(Command::Send { thread, text, attachments: Vec::new(), delivery: Delivery::Queue });
        }
        self.save();
    }
}

/// What the agent is asked about a failed check, with its log where there is one.
fn fix(texts: &Texts, check: &str, number: u64, log: Option<&str>) -> String {
    let asked = texts.fix_check.replacen("{}", check, 1).replacen("{}", &number.to_string(), 1);
    match log {
        Some(log) => format!("{asked}\n\n```text\n{}\n```\n", log.trim_end()),
        None => asked,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crucible_proto::{Check, Remark};

    fn texts() -> &'static Texts {
        Texts::of(None)
    }

    fn pull(head: &str, conflicts: bool) -> Pull {
        let mut pull: Pull = serde_json::from_value(serde_json::json!({
            "number": 7, "title": "x", "url": "u", "state": "Open", "base": "main", "head": head,
        }))
        .unwrap();
        pull.conflicts = conflicts;
        pull
    }

    fn failed(name: &str, url: Option<&str>) -> Check {
        Check { name: name.into(), state: CheckState::Failed, url: url.map(Into::into) }
    }

    fn remark(at: Time, body: &str, review: Option<Reviewed>) -> Remark {
        Remark { author: "ana".into(), at, body: body.into(), review, on: None }
    }

    #[test]
    fn a_failed_check_is_told_once_for_each_commit_with_its_log() {
        let mut watch = Watch::new(100);
        let (said, ask) = watch.pulled(Some(&pull("a1", false)), texts());
        assert!(said.is_empty() && ask);
        let checks = vec![failed("Tests", Some("log-1")), failed("Lint", None)];
        let detail = PullDetail { checks, ..PullDetail::default() };
        let (said, asked) = watch.detailed(7, &detail, texts());
        assert_eq!(asked, ["log-1"]);
        assert_eq!(said.len(), 1);
        assert!(said[0].contains("“Lint”") && said[0].contains("#7"), "{said:?}");
        let told = watch.logged("log-1", &Ok("error: boom".into()), texts()).unwrap();
        assert!(told.contains("“Tests”") && told.contains("```text\nerror: boom\n```"), "{told}");
        // Asked again, nothing is new.
        assert_eq!(watch.detailed(7, &detail, texts()), (Vec::new(), Vec::new()));
        assert_eq!(watch.logged("log-1", &Ok(String::new()), texts()), None);
        // A new commit that fails again is told again.
        watch.pulled(Some(&pull("b2", false)), texts());
        assert_eq!(watch.detailed(7, &detail, texts()).1, ["log-1"]);
    }

    #[test]
    fn remarks_since_watching_began_are_told_together_once() {
        let mut watch = Watch::new(100);
        watch.pulled(Some(&pull("a1", false)), texts());
        let remarks = vec![
            remark(50, "From before", None),
            remark(150, "Please rename it", None),
            remark(160, "", Some(Reviewed::Refused)),
            remark(170, "", Some(Reviewed::Approved)),
        ];
        let detail = PullDetail { remarks, ..PullDetail::default() };
        let (said, _) = watch.detailed(7, &detail, texts());
        assert_eq!(said.len(), 1);
        let said = &said[0];
        assert!(said.contains("Please rename it") && said.contains(texts().watch_changes_wanted), "{said}");
        assert!(!said.contains("From before"), "{said}");
        assert!(watch.detailed(7, &detail, texts()).0.is_empty());
    }

    #[test]
    fn conflicts_are_told_once_and_a_closed_pull_request_says_nothing() {
        let mut watch = Watch::new(0);
        let (said, _) = watch.pulled(Some(&pull("a1", true)), texts());
        assert!(said[0].contains("#7") && said[0].contains("main"), "{said:?}");
        assert!(watch.pulled(Some(&pull("a1", true)), texts()).0.is_empty());
        let detail = PullDetail { checks: vec![failed("Tests", None)], ..PullDetail::default() };
        assert_eq!(watch.pulled(None, texts()), (Vec::new(), false));
        assert!(watch.detailed(7, &detail, texts()).0.is_empty(), "no pull request is known");
    }
}
