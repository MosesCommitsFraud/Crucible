//! What the user began with pull requests and did not finish: comments on their lines, the words to them, and which
//! files were seen. It is there again whenever the pull request is, also after the next start.

use crucible_diff::Comment;
use crucible_proto::{ProjectId, PullAct, PullDetail};
use rune::TextEdit;
use serde::{Deserialize, Serialize};

use crate::app::App;

/// Of more pull requests than this, the oldest are forgotten.
const MOST: usize = 200;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Begun {
    project: ProjectId,
    number: u64,
    #[serde(default)]
    comments: Vec<Comment>,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    viewed: Vec<u64>,
}

impl Begun {
    fn is_of(&self, (project, number): (ProjectId, u64)) -> bool {
        (self.project, self.number) == (project, number)
    }
}

impl App {
    /// That of all pull requests, the one in sight last.
    pub fn begun_pulls(&self) -> Vec<Begun> {
        let Some(of) = self.pulls.viewing else { return self.begun.clone() };
        let files = &self.pulls.files;
        let here = Begun {
            project: of.0,
            number: of.1,
            comments: files.comments(),
            summary: self.pulls.summary.text.clone(),
            viewed: files.viewed().to_vec(),
        };
        let some = !here.comments.is_empty() || !here.summary.trim().is_empty() || !here.viewed.is_empty();
        let others = self.begun.iter().filter(|it| !it.is_of(of)).cloned();
        let mut all: Vec<_> = others.chain(some.then_some(here)).collect();
        all.drain(..all.len().saturating_sub(MOST));
        all
    }

    /// Before another one, or none, is in sight.
    pub fn put_pull_by(&mut self) {
        self.begun = self.begun_pulls();
    }

    pub fn take_pull_up(&mut self) {
        let Some(of) = self.pulls.viewing else { return };
        let Some(it) = self.begun.iter().find(|it| it.is_of(of)).cloned() else { return };
        self.pulls.files.set_comments(it.comments);
        self.pulls.files.set_viewed(it.viewed);
        self.pulls.summary = TextEdit::new(it.summary);
    }

    /// Marks the files in the changes that count as viewed on the server, where it keeps that.
    pub fn place_ticks(&mut self) {
        let Some(PullDetail { viewed: Some(viewed), .. }) = self.pulls.known() else { return };
        // What was marked in the meantime is newer.
        if self.pulls.ticking == 0 {
            let viewed = viewed.clone();
            self.pulls.files.tick(viewed);
        }
    }

    /// The user has seen a file of the changes, or wants to see it again.
    pub fn tick_pull_file(&mut self, path: &str, seen: bool) {
        let Some(Ok(PullDetail { viewed: Some(viewed), .. })) = &mut self.pulls.detail else { return };
        viewed.retain(|it| it != path);
        if seen {
            viewed.push(path.to_owned());
        }
        let (Some((project, number)), Some(link)) = (self.pulls.viewing, &self.link) else { return };
        link.act_on_page(project, number, PullAct::Seen { path: path.to_owned(), seen });
        self.pulls.ticking += 1;
    }

    /// The server heard of it. If it refused, the mark is taken back.
    pub fn pull_file_ticked(&mut self, path: &str, seen: bool, refused: bool) {
        self.pulls.ticking = self.pulls.ticking.saturating_sub(1);
        if let (true, Some(Ok(PullDetail { viewed: Some(viewed), .. }))) = (refused, &mut self.pulls.detail) {
            viewed.retain(|it| it != path);
            if !seen {
                viewed.push(path.to_owned());
            }
        }
        self.place_ticks();
    }
}
