//! What the servers said last about pull requests and issues, for the next window. It shows that at once, and asks again.

use std::path::{Path, PathBuf};

use crucible_proto::{Issue, IssueDetail, IssueQuery, LinkKey, ProjectId, Pull, PullDetail, PullQuery, Time};
use serde::{Deserialize, Serialize};

use crate::app::App;
use crate::memory;

const FILE: &str = "heard.json";
/// How long what is new waits for more, as all of it is written each time.
const PACE: Time = 10_000;
/// How many answers are kept of each project, and how many lines of each.
pub const ANSWERS: usize = 3;
pub const LINES: usize = 50;

#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Heard {
    pub pulls: Vec<(ProjectId, PullQuery, Vec<Pull>, bool)>,
    pub issues: Vec<(ProjectId, IssueQuery, Vec<Issue>, bool)>,
    /// Those that were seen last, the newest first.
    pub pull_pages: Vec<(LinkKey, PullDetail)>,
    pub issue_pages: Vec<(LinkKey, IssueDetail)>,
}

#[derive(Default)]
pub struct Keeping {
    path: Option<PathBuf>,
    /// Since when something is new that is not written.
    since: Option<Time>,
}

impl App {
    /// Takes up what the last window heard. Without that everything is asked for anyway, so nothing is said about it.
    pub fn recall_heard(&mut self, folder: &Path) {
        let path = folder.join(FILE);
        let read = std::fs::read(&path).ok().and_then(|it| serde_json::from_slice::<Heard>(&it).ok());
        self.forge_memory.path = Some(path);
        let Some(heard) = read else { return };
        self.pull_list.recall(heard.pulls);
        self.issue_list.recall(heard.issues);
        self.ahead.recall(heard.pull_pages, heard.issue_pages);
    }

    pub fn heard_something(&mut self) {
        if self.forge_memory.since.is_none() {
            self.forge_memory.since = Some((self.clock)());
        }
    }

    /// Writes it once it is time, beside the window, as it may be much.
    pub fn keep_heard(&mut self, now: Time) {
        if self.forge_memory.since.is_none_or(|it| now.saturating_sub(it) < PACE) {
            return;
        }
        self.forge_memory.since = None;
        let Some(path) = self.forge_memory.path.clone() else { return };
        let heard = self.heard_now();
        std::thread::spawn(move || write(&path, &heard));
    }

    fn heard_now(&self) -> Heard {
        let here = |it: &ProjectId| self.state.projects.contains_key(it);
        let (mut pull_pages, mut issue_pages) = self.ahead.kept();
        pull_pages.retain(|it| here(&it.0.project));
        issue_pages.retain(|it| here(&it.0.project));
        let (mut pulls, mut issues) = (self.pull_list.kept(), self.issue_list.kept());
        pulls.retain(|it| here(&it.0));
        issues.retain(|it| here(&it.0));
        Heard { pulls, issues, pull_pages, issue_pages }
    }

    #[cfg(test)]
    pub fn write_heard(&self) {
        write(self.forge_memory.path.as_ref().expect("a folder"), &self.heard_now());
    }
}

fn write(path: &Path, heard: &Heard) {
    let written = serde_json::to_vec(heard).map_err(std::io::Error::from);
    if let Err(error) = written.and_then(|it| memory::write(path, &it)) {
        eprintln!("could not write {}: {error}", path.display());
    }
}
