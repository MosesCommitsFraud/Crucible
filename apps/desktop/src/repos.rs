//! What the user set for repositories, and how a pull request is merged if nothing is picked for it.

use crucible_proto::{Command, Merging, OwnRepos, ProjectId, Repos};

use crate::app::App;

impl App {
    /// It holds here at once, so that whatever is set next builds on it before the daemon answered.
    pub fn set_repos(&mut self, change: impl FnOnce(&mut Repos)) {
        let mut next = self.state.repos.clone();
        change(&mut next);
        if next != self.state.repos {
            self.state.repos = next.clone();
            self.run(Command::SetRepos { repos: next });
        }
    }

    /// What the project says whose settings are shown, if one is shown.
    pub fn own_repos(&self) -> Option<OwnRepos> {
        self.scope().map(|it| self.state.repos.projects.get(&it).copied().unwrap_or_default())
    }

    pub fn change_own_repos(&mut self, project: ProjectId, change: impl FnOnce(&mut OwnRepos)) {
        self.set_repos(|it| {
            let own = it.projects.entry(project).or_default();
            change(own);
            if *own == OwnRepos::default() {
                it.projects.remove(&project);
            }
        });
    }

    /// How a pull request of the project is merged as long as nothing else is picked: as the user set it, or as the
    /// last time here.
    pub fn usual_merge(&self, project: Option<ProjectId>) -> Option<Merging> {
        self.state.repos.of(project).2.fixed().or(self.last_merge)
    }
}
