//! Asks for the pull request or issue the pointer or the keyboard rests on, so that it is there when it is opened. The
//! last few that were seen are kept too, and show at once until the forge has answered again.

use std::time::Duration;

use crucible_proto::{IssueDetail, LinkKey, LinkedItem, PullDetail, Time};
use rune::Tx;

use crate::app::App;

/// How long it has to rest there. Passing over asks for nothing.
const REST: Time = 150;
/// An answer that is not older than this needs no other.
const FRESH: Time = 15_000;
/// How many of each are kept.
const KEPT: usize = 40;

#[derive(Default)]
pub struct Ahead {
    /// Where the pointer is.
    pointed: Option<LinkKey>,
    /// What the pointer or the keyboard is on, and since when. `None` after that once it was asked for.
    rests: Option<(LinkKey, Option<Time>)>,
    /// What was asked for and has not come yet.
    awaited: Option<LinkKey>,
    pulls: Vec<(LinkKey, Time, PullDetail)>,
    issues: Vec<(LinkKey, Time, IssueDetail)>,
}

/// How the line of one is known.
pub fn line(of: LinkKey) -> String {
    format!("{}-{}-{}", if of.issue { "issue" } else { "pull" }, of.project, of.number)
}

/// Which one a line is of.
fn read(line: &str) -> Option<LinkKey> {
    let (what, rest) = line.split_once('-')?;
    let (project, number) = rest.rsplit_once('-')?;
    let issue = match what {
        "issue" => true,
        "pull" => false,
        _ => return None,
    };
    Some(LinkKey { project: project.parse().ok()?, issue, number: number.parse().ok()? })
}

/// The longest that the next window gets to know, in bytes. Longer ones are rare, and asked for again.
const LONGEST: usize = 256 * 1024;

fn is_short(it: &impl serde::Serialize) -> bool {
    serde_json::to_vec(it).is_ok_and(|it| it.len() <= LONGEST)
}

/// Details with what they are of.
type Known<T> = Vec<(LinkKey, T)>;

impl Ahead {
    pub fn pull(&self, of: LinkKey) -> Option<&PullDetail> {
        self.pulls.iter().find(|it| it.0 == of).map(|it| &it.2)
    }

    pub fn issue(&self, of: LinkKey) -> Option<&IssueDetail> {
        self.issues.iter().find(|it| it.0 == of).map(|it| &it.2)
    }

    /// What the next window goes on with.
    pub fn kept(&self) -> (Known<PullDetail>, Known<IssueDetail>) {
        let pulls = self.pulls.iter().filter(|it| is_short(&it.2)).map(|it| (it.0, it.2.clone()));
        let issues = self.issues.iter().filter(|it| is_short(&it.2)).map(|it| (it.0, it.2.clone()));
        (pulls.collect(), issues.collect())
    }

    /// It is old by now, so each is asked for again once it is opened.
    pub fn recall(&mut self, pulls: Known<PullDetail>, issues: Known<IssueDetail>) {
        self.pulls = pulls.into_iter().take(KEPT).map(|(of, it)| (of, 0, it)).collect();
        self.issues = issues.into_iter().take(KEPT).map(|(of, it)| (of, 0, it)).collect();
    }

    /// What the last answer about one said of the thing itself.
    pub fn item(&self, of: LinkKey) -> Option<LinkedItem> {
        if of.issue {
            let found = &self.issues.iter().find(|it| it.0 == of)?.2;
            return found.issue.clone().map(LinkedItem::Issue);
        }
        let found = &self.pulls.iter().find(|it| it.0 == of)?.2;
        found.pull.clone().map(LinkedItem::Pull)
    }
}

impl App {
    pub fn point_ahead(&mut self, of: LinkKey, inside: bool) {
        if inside {
            self.ahead.pointed = Some(of);
        } else if self.ahead.pointed == Some(of) {
            self.ahead.pointed = None;
        }
    }

    pub fn keep_ahead(&mut self, now: Time, tx: &mut Tx) {
        let on = self.ahead.pointed.or_else(|| tx.focused().and_then(read));
        if self.ahead.rests.map(|it| it.0) != on {
            self.ahead.rests = on.map(|it| (it, Some(now)));
        }
        let Some((of, Some(since))) = self.ahead.rests else { return };
        let rest = (since + REST).saturating_sub(now);
        if rest > 0 {
            return tx.wake_after(Duration::from_millis(rest));
        }
        self.ahead.rests = Some((of, None));
        self.ask_ahead(of, now);
    }

    pub fn ask_ahead(&mut self, of: LinkKey, now: Time) {
        let viewing = if of.issue { self.issues.viewing } else { self.pulls.viewing };
        let at = if of.issue {
            self.ahead.issues.iter().find(|it| it.0 == of).map(|it| it.1)
        } else {
            self.ahead.pulls.iter().find(|it| it.0 == of).map(|it| it.1)
        };
        let known = at.is_some_and(|it| now.saturating_sub(it) < FRESH);
        if known || viewing == Some((of.project, of.number)) || self.ahead.awaited == Some(of) {
            return;
        }
        let Some(link) = &self.link else { return };
        if of.issue {
            link.issue_detail(of.project, of.number);
        } else {
            link.pull_detail(of.project, of.number);
        }
        self.ahead.awaited = Some(of);
    }

    #[cfg(test)]
    pub fn rested_on(&self) -> Option<LinkKey> {
        self.ahead.rests.filter(|it| it.1.is_none()).map(|it| it.0)
    }

    /// Something was heard about one, whoever asked.
    pub fn heard_ahead(&mut self, of: LinkKey) {
        self.heard_ready(of);
        self.ahead.awaited = self.ahead.awaited.filter(|it| *it != of);
    }

    /// Whether the answer about one that is opened now is on its way, or as good as new.
    pub fn is_ahead(&self, of: LinkKey, at: Option<Time>) -> bool {
        self.ahead.awaited == Some(of) || at.is_some_and(|it| (self.clock)().saturating_sub(it) < FRESH)
    }

    /// `at` is when the forge said so.
    pub fn keep_pull_ahead(&mut self, of: LinkKey, detail: PullDetail, at: Time) {
        self.heard_something();
        let kept = &mut self.ahead.pulls;
        kept.retain(|it| it.0 != of);
        kept.insert(0, (of, at, detail));
        kept.truncate(KEPT);
    }

    pub fn pull_ahead(&mut self, of: LinkKey) -> Option<(Time, PullDetail)> {
        let at = self.ahead.pulls.iter().position(|it| it.0 == of)?;
        let (_, at, detail) = self.ahead.pulls.remove(at);
        Some((at, detail))
    }

    pub fn keep_issue_ahead(&mut self, of: LinkKey, detail: IssueDetail, at: Time) {
        self.heard_something();
        let kept = &mut self.ahead.issues;
        kept.retain(|it| it.0 != of);
        kept.insert(0, (of, at, detail));
        kept.truncate(KEPT);
    }

    pub fn issue_ahead(&mut self, of: LinkKey) -> Option<(Time, IssueDetail)> {
        let at = self.ahead.issues.iter().position(|it| it.0 == of)?;
        let (_, at, detail) = self.ahead.issues.remove(at);
        Some((at, detail))
    }
}
