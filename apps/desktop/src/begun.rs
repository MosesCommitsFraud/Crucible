//! What the user began with pull requests and issues and did not finish: comments, answers, reviews, and which files
//! were seen. It is there again whenever the pull request or the issue is, also after the next start.

use crucible_diff::Comment;
use crucible_proto::{LinkKey, ProjectId, PullAct, PullDetail};
use rune::TextEdit;
use serde::{Deserialize, Serialize};

use crate::app::App;

/// Of more than this, the oldest are forgotten.
const MOST: usize = 200;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Begun {
    project: ProjectId,
    number: u64,
    /// It is an issue and no pull request.
    #[serde(default)]
    issue: bool,
    /// The one below everything.
    #[serde(default)]
    comment: String,
    /// The discussion that is being answered, and the answer.
    #[serde(default)]
    answering: Option<(String, String)>,
    #[serde(default)]
    comments: Vec<Comment>,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    viewed: Vec<u64>,
    /// The review that is on its way.
    #[serde(skip)]
    sent: Option<Sent>,
}

/// The comments on lines and the summary of a review, as they were sent.
pub type Sent = (Vec<Comment>, String);

impl Begun {
    fn of(LinkKey { project, issue, number }: LinkKey) -> Self {
        Self {
            project,
            number,
            issue,
            comment: String::new(),
            answering: None,
            comments: Vec::new(),
            summary: String::new(),
            viewed: Vec::new(),
            sent: None,
        }
    }

    fn is_of(&self, of: LinkKey) -> bool {
        (self.project, self.number, self.issue) == (of.project, of.number, of.issue)
    }

    fn is_empty(&self) -> bool {
        self.comment.trim().is_empty()
            && self.answering.as_ref().is_none_or(|it| it.1.trim().is_empty())
            && self.comments.is_empty()
            && self.summary.trim().is_empty()
            && self.viewed.is_empty()
            && self.sent.is_none()
    }
}

impl Begun {
    /// A comment was put there.
    pub fn commented(&mut self, body: &str) {
        if self.comment.trim() == body {
            self.comment.clear();
        }
    }

    pub fn answered(&mut self, discussion: &str, said: &str) {
        self.answering.take_if(|it| it.0 == discussion && it.1.trim() == said);
    }

    /// What was sent of the review leaves, unless it `failed`.
    pub fn reviewed(&mut self, failed: bool) {
        let Some((comments, summary)) = self.sent.take().filter(|_| !failed) else { return };
        self.comments.retain(|it| !comments.contains(it));
        if self.summary == summary {
            self.summary.clear();
        }
    }
}

impl App {
    /// All of it, that of what is in sight last.
    pub fn all_begun(&self) -> Vec<Begun> {
        let pulls = &self.pulls;
        let issue = self.issues.viewing.map(|(project, number)| {
            let comment = self.issues.comment.text.clone();
            Begun { comment, ..Begun::of(LinkKey { project, issue: true, number }) }
        });
        let pull = pulls.viewing.map(|(project, number)| Begun {
            comment: pulls.comment.text.clone(),
            answering: pulls.answering.as_ref().map(|it| (it.0.clone(), it.1.text.clone())),
            comments: pulls.files.comments(),
            summary: pulls.summary.text.clone(),
            viewed: pulls.files.viewed().to_vec(),
            sent: pulls.sent.clone(),
            ..Begun::of(LinkKey { project, issue: false, number })
        });
        let mut all = self.begun.clone();
        for here in issue.into_iter().chain(pull) {
            let of = LinkKey { project: here.project, issue: here.issue, number: here.number };
            all.retain(|it| !it.is_of(of));
            all.extend((!here.is_empty()).then_some(here));
        }
        all.drain(..all.len().saturating_sub(MOST));
        all
    }

    /// Before another one, or none, is in sight.
    pub fn put_begun_by(&mut self) {
        self.begun = self.all_begun();
    }

    fn begun_of(&self, of: LinkKey) -> Option<Begun> {
        self.begun.iter().find(|it| it.is_of(of)).cloned()
    }

    pub fn take_pull_up(&mut self) {
        let Some((project, number)) = self.pulls.viewing else { return };
        let Some(it) = self.begun_of(LinkKey { project, issue: false, number }) else { return };
        self.pulls.files.set_comments(it.comments);
        self.pulls.files.set_viewed(it.viewed);
        self.pulls.summary = TextEdit::new(it.summary);
        self.pulls.comment = TextEdit::new(it.comment);
        self.pulls.answering = it.answering.map(|(of, said)| (of, TextEdit::new(said)));
        self.pulls.sent = it.sent;
    }

    pub fn take_issue_up(&mut self) {
        let Some((project, number)) = self.issues.viewing else { return };
        if let Some(it) = self.begun_of(LinkKey { project, issue: true, number }) {
            self.issues.comment = TextEdit::new(it.comment);
        }
    }

    /// Something arrived whose page is not in sight any more, so it does not wait there.
    pub fn sent_unseen(&mut self, of: LinkKey, clear: impl Fn(&mut Begun)) {
        self.begun.iter_mut().filter(|it| it.is_of(of)).for_each(clear);
        self.begun.retain(|it| !it.is_empty());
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
