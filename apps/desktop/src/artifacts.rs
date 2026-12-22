//! What was put beside the pull request in sight, one page at a time.

use crucible_proto::{Failure, ProjectId, PullArtifacts};

use crate::app::App;
use crate::pulls::PullTab;

/// A commit, and which page of what belongs to it.
type Which = (String, u32);

#[derive(Default)]
pub struct Artifacts {
    /// Counted from 0.
    pub page: u32,
    /// The one that is read, by its number.
    pub open: Option<u64>,
    /// What was asked for last, and what is known of it.
    asked: Option<Which>,
    pub known: Option<Result<PullArtifacts, Failure>>,
}

impl App {
    /// Asks for the page in sight. What is there stays until the answer comes, if it is about the same.
    pub fn look_at_artifacts(&mut self) {
        if self.pulls.tab != PullTab::Artifacts || !self.pulls.known().is_some_and(|it| it.can.artifacts) {
            return;
        }
        let head = self.viewed_pull().map(|it| it.head.clone()).unwrap_or_default();
        let seen = &mut self.pulls.artifacts;
        if seen.asked.as_ref().is_some_and(|it| it.0 != head) {
            (seen.page, seen.open) = (0, None);
        }
        let which = (head, seen.page + 1);
        if seen.asked.as_ref() != Some(&which) || matches!(seen.known, Some(Err(_))) {
            seen.known = None;
        }
        seen.asked = Some(which.clone());
        if let (Some((project, number)), Some(link)) = (self.pulls.viewing, &self.link) {
            link.pull_artifacts(project, number, which.0, which.1);
        }
    }

    pub fn show_artifacts(&mut self, page: u32) {
        (self.pulls.artifacts.page, self.pulls.artifacts.open) = (page, None);
        self.look_at_artifacts();
    }

    pub fn turn_artifact(&mut self, number: u64) {
        let open = &mut self.pulls.artifacts.open;
        *open = (*open != Some(number)).then_some(number);
    }

    pub fn pull_artifacts_known(
        &mut self,
        pull: (ProjectId, u64),
        which: &Which,
        found: Result<PullArtifacts, Failure>,
    ) {
        if self.pulls.viewing != Some(pull) || self.pulls.artifacts.asked.as_ref() != Some(which) {
            return;
        }
        self.pulls.artifacts.known = Some(found);
    }
}
