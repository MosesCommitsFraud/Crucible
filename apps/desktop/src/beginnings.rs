//! Projects without a repository, and those whose repository has no commit yet.

use std::collections::HashSet;

use crucible_proto::{Failure, ProjectId, Repository};

use crate::alike::Kin;
use crate::app::App;

#[derive(Default)]
pub struct Beginnings {
    /// Their repositories wait for the first commit.
    fresh: HashSet<ProjectId>,
    /// Those that get one right now.
    makes: HashSet<ProjectId>,
}

impl App {
    pub fn repository_known(&mut self, project: ProjectId, found: Option<Repository>, fresh: bool) {
        self.list.kin.insert(project, Kin::of(found.as_ref()));
        self.repositories.insert(project, found);
        if fresh {
            self.beginnings.fresh.insert(project);
        } else {
            self.beginnings.fresh.remove(&project);
        }
        self.settle_weighing();
    }

    /// The project in front, if Git knows nothing of its folder, and whether that is about to change.
    pub fn lacks_repository(&self) -> Option<bool> {
        let project = self.in_front()?;
        let lacks = self.repositories.get(&project)?.is_none() && !self.beginnings.fresh.contains(&project);
        lacks.then(|| self.beginnings.makes.contains(&project))
    }

    pub fn init_repository(&mut self) {
        if let (Some(project), Some(link)) = (self.in_front(), &self.link)
            && self.beginnings.makes.insert(project)
        {
            link.init_repository(project);
        }
    }

    pub fn initialized(&mut self, project: ProjectId, result: Result<(Option<Repository>, bool), Failure>) {
        self.beginnings.makes.remove(&project);
        match result {
            Ok((found, fresh)) => {
                self.repository_known(project, found, fresh);
                self.look_at_changes();
            }
            Err(problem) => self.problem = Some(problem),
        }
    }
}
