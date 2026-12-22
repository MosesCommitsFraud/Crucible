//! The issues and pull requests that a message can name.

use crucible_proto::{Failure, Issue, IssueQuery, ProjectId, Pull, PullQuery};

use super::Offer;
use crate::app::App;
use crate::link::{IssuesAsked, IssuesFound, IssuesOf, PullsAsked, PullsFound};

/// So many of each are asked for.
const MANY: u16 = 50;
/// So many are offered after a number sign.
const MOST: usize = 12;
/// The same after an at sign, which leaves room for files.
const FEW: usize = 4;

#[derive(Default)]
pub(super) struct Forge {
    /// Whose they are, and where its issues are.
    of: Option<IssuesOf>,
    /// The issues, the pull requests that wait and those that ended come one after the other.
    awaited: u8,
    pulls: Vec<Pull>,
    issues: Vec<Issue>,
    failed: bool,
}

impl Forge {
    pub(super) fn is_awaited(&self) -> bool {
        self.awaited > 0
    }

    pub(super) fn is_unreadable(&self) -> bool {
        self.failed
    }

    pub(super) fn pull(&self, number: u64) -> Option<&Pull> {
        self.pulls.iter().find(|it| it.number == number)
    }

    pub(super) fn issue(&self, called: &str) -> Option<&Issue> {
        self.issues.iter().find(|it| it.called() == called)
    }

    fn pulls_like(&self, word: &str) -> impl Iterator<Item = Offer> {
        let like = move |it: &&Pull| {
            it.number.to_string().starts_with(word) || it.title.to_lowercase().contains(word)
        };
        self.pulls.iter().filter(like).map(|it| Offer::Pull(it.number))
    }

    /// The one that is called like that comes first.
    fn issues_like(&self, word: &str) -> impl Iterator<Item = Offer> {
        let mut like: Vec<_> = self.issues.iter().map(Issue::called).zip(&self.issues).collect();
        like.retain(|(called, it)| format!("{called} {}", it.title).to_lowercase().contains(word));
        like.sort_by_key(|it| !is(&it.0, word));
        like.into_iter().map(|it| Offer::Issue(it.0))
    }
}

/// Whether an issue is called by that word.
fn is(called: &str, word: &str) -> bool {
    called.trim_start_matches('#').eq_ignore_ascii_case(word)
}

impl App {
    fn has_forge(&self) -> bool {
        self.named_project().is_some_and(|it| self.menus.forge.of == Some(self.issues_of(it)))
    }

    pub(super) fn ask_forge(&mut self) {
        let Some(project) = self.named_project() else { return };
        if self.menus.forge.is_awaited() {
            return;
        }
        let of = self.issues_of(project);
        let Some(link) = &self.link else { return };
        for query in [PullQuery::open(), PullQuery::ended()] {
            link.pulls(project, PullsAsked { query, most: MANY });
        }
        link.issues(of.clone(), IssuesAsked { query: IssueQuery::open(), most: MANY });
        let known = std::mem::take(&mut self.menus.forge);
        let known = if known.of.as_ref() == Some(&of) { known } else { Forge::default() };
        self.menus.forge = Forge { of: Some(of), awaited: 3, failed: false, ..known };
    }

    pub fn namable_pulls(
        &mut self,
        project: ProjectId,
        asked: &PullsAsked,
        result: &Result<PullsFound, Failure>,
    ) {
        let ended = asked.query == PullQuery::ended();
        if !ended && asked.query != PullQuery::open() {
            return;
        }
        let of = self.issues_of(project);
        let forge = &mut self.menus.forge;
        if forge.of.get_or_insert(of).project != project {
            return;
        }
        forge.awaited = forge.awaited.saturating_sub(1);
        match result {
            Ok(found) => {
                forge.pulls.retain(|it| !found.pulls.iter().any(|new| new.number == it.number));
                // Those that wait come first.
                let at = if ended { forge.pulls.len() } else { 0 };
                forge.pulls.splice(at..at, found.pulls.iter().cloned());
            }
            Err(_) => forge.failed = true,
        }
    }

    pub fn namable_issues(
        &mut self,
        of: &IssuesOf,
        asked: &IssuesAsked,
        result: &Result<IssuesFound, Failure>,
    ) {
        let forge = &mut self.menus.forge;
        if asked.query != IssueQuery::open() || forge.of.get_or_insert_with(|| of.clone()) != of {
            return;
        }
        forge.awaited = forge.awaited.saturating_sub(1);
        if let Ok(found) = result {
            forge.issues.clone_from(&found.issues);
        }
    }

    /// Neither kind pushes the other out of sight.
    pub(super) fn of_forge(&self, word: &str) -> Vec<Offer> {
        if !self.has_forge() {
            return Vec::new();
        }
        let mut pulls: Vec<_> = self.menus.forge.pulls_like(word).take(MOST).collect();
        let mut issues: Vec<_> = self.menus.forge.issues_like(word).take(MOST).collect();
        if !pulls.is_empty() && !issues.is_empty() {
            pulls.truncate(MOST / 2);
            issues.truncate(MOST / 2);
        }
        let exact = matches!(issues.first(), Some(Offer::Issue(called)) if is(called, word));
        if exact { [issues, pulls].concat() } else { [pulls, issues].concat() }
    }

    /// The at sign alone is for files.
    pub(super) fn few_of_forge(&self, word: &str) -> Vec<Offer> {
        if word.is_empty() || !self.has_forge() {
            return Vec::new();
        }
        let forge = &self.menus.forge;
        forge.issues_like(word).take(FEW).chain(forge.pulls_like(word).take(FEW)).collect()
    }
}
