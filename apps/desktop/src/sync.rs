//! How the branch of the project in sight stands to the server's, and bringing the two together. What is new on the
//! server is asked for now and then while the project is in sight.

use crucible_proto::{Failure, ProjectId, Time, Tracking};

use crate::app::App;

/// How long what is known of the server counts before it is asked again.
pub const FRESH: Time = 5 * 60 * 1000;

#[derive(Default)]
pub struct Sync {
    of: Option<ProjectId>,
    pub tracking: Option<Tracking>,
    pub busy: bool,
    /// When the server was last asked.
    fetched: Option<Time>,
}

impl App {
    /// Asks how the project's branch stands, and the server too if that was long ago.
    pub fn look_at_sync(&mut self) {
        let project = self.project();
        if self.open.is_some() {
            return;
        }
        if self.sync.of != project {
            self.sync = Sync { of: project, ..Sync::default() };
        }
        let now = (self.clock)();
        let fetch = self.sync.fetched.is_none_or(|it| now.saturating_sub(it) > FRESH);
        if let (Some(project), Some(link)) = (project, &self.link) {
            if fetch {
                self.sync.fetched = Some(now);
            }
            link.tracking(project, fetch);
        }
    }

    pub fn tracking_known(
        &mut self,
        project: ProjectId,
        found: Result<Option<Tracking>, Failure>,
        synced: bool,
    ) {
        if self.sync.of != Some(project) {
            return;
        }
        if synced {
            self.sync.busy = false;
        }
        match found {
            Ok(tracking) => self.sync.tracking = tracking,
            // Only a sync that was asked for says why it failed.
            Err(failure) if synced => self.problem = Some(failure),
            Err(_) => {}
        }
    }

    /// Whether the project in sight has a branch that is not just as the server has it.
    pub fn can_sync(&self) -> bool {
        let apart = |it: &Tracking| it.upstream.is_none() || it.ahead + it.behind > 0;
        self.open.is_none() && !self.sync.busy && self.sync.tracking.as_ref().is_some_and(apart)
    }

    pub fn sync_project(&mut self) {
        if self.sync.busy {
            return;
        }
        if let (Some(project), Some(link)) = (self.sync.of, &self.link) {
            self.sync.busy = true;
            link.sync(project);
        }
    }
}
