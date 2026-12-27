//! One pull request beside the list of them: what is known of it, and what the user does with it.

use std::cell::Cell;
use std::time::Duration;

use crucible_diff::{Review, Talk};
use crucible_kit::{Look, button, working};
use crucible_proto::{
    Changes, Discussing, Discussion, Failure, LineRemark, LinkKey, LinkedItem, MergeAct, Merging, ProjectId,
    Pull, PullAct, PullDetail, PullEdit, PullFacet, PullState, ThreadId, ThreadState, Time, Verdict,
};
use crucible_theme::{font, size};
use rune::{Color, El, LinkPaint, Span, TextEdit, Tx, col, row, text};
use rune_kit::{Markdown, MarkdownStyle, MenuState};

use crate::app::{App, Notice};
use crate::artifacts::Artifacts;
use crate::begun::Sent;
use crate::desk::{Desk, Field, On};
use crate::project::{Listed, hint};
use crate::pull_page::approve::Approval;
use crate::pull_page::asks::About;
use crate::pull_page::{inline, remarks};
use crate::reason;
use crate::toasts::Tone;

/// How long a press waits for the second one that confirms it, and how long it says that something was copied.
pub const SURE: Time = 3_000;
/// What comes sooner after the press that asks belongs to a double click. Nobody has read the question by then.
pub const TWICE: Time = 400;
const COPIED: Time = 2_000;
/// From how far down on the name of the pull request is out of sight, and how much there has to be below. The head
/// gets lower then, and without this much it would grow back at once.
const PASSED: f32 = 24.0;
const ENOUGH: f32 = 200.0;

#[derive(Default)]
pub struct Pulls {
    /// The one in sight, and what of it.
    pub viewing: Option<(ProjectId, u64)>,
    pub detail: Option<Result<PullDetail, Failure>>,
    pub tab: PullTab,
    pub desk: Desk,
    pub scrolled: bool,
    /// What it changes, and the user's comments on it.
    pub files: Review,
    files_asked: bool,
    pub files_failed: Option<Failure>,
    /// The same of the one commit that is shown.
    pub commit_failed: Option<Failure>,
    /// The newest commit when the changes were asked for. A review and a merge are of this one.
    pub seen: Option<String>,
    /// What one of its commits changes, in place of all of it.
    pub commit: Option<String>,
    pub commit_files: Review,
    /// How many marks on files the server has not heard of yet.
    pub ticking: usize,
    /// The file to go to once the changes are there.
    seeks: Option<String>,
    /// The review that is being written, beside the comments on the lines.
    pub verdict: Verdict,
    pub summary: TextEdit,
    /// What of it is on its way.
    pub sent: Option<Sent>,
    pub approval: Approval,
    /// The comment that is being written.
    pub comment: TextEdit,
    /// The field for either is open, and is the one for the review.
    pub composing: bool,
    pub reviews: bool,
    /// The check that was chosen, by its name.
    pub check: Option<String>,
    /// The log of the check in sight, by the address of the check. `None` while it is asked for.
    pub log: Option<(String, Option<Result<String, Failure>>)>,
    pub whole_log: bool,
    pub artifacts: Artifacts,
    /// Remarks of programs are left out, and what is settled or was set aside.
    pub no_bots: bool,
    pub no_settled: bool,
    /// The newest comments come first.
    pub newest: bool,
    /// The oldest come first in the timeline.
    pub oldest_event: bool,
    /// How many more times ten comments are shown.
    pub further: usize,
    /// The discussions that are being answered, and the answers.
    pub answering: Vec<(String, TextEdit)>,
    /// What comes for the field of an answer that is closed already.
    no_answer: TextEdit,
    /// The discussion whose change is on its way.
    pub discussing: Option<String>,
    /// A change is on its way.
    pub editing: bool,
    /// The way of merging that is chosen, instead of the user's usual one.
    pub way: Option<Merging>,
    /// What is done about the merge, while it is on its way.
    pub merging: Option<MergeAct>,
    /// Anything else that is on its way.
    pub acting: Option<PullAct>,
    /// What waits for a second press, and since when.
    armed: Option<(Armed, Time)>,
    copied: Option<(String, Time)>,
    pub menus: [MenuState; 5],
    /// What stands behind its base is explained.
    pub behind: bool,
    /// Its branch is being brought here, and what the thread on it is told.
    pub starting: Option<(Start, String)>,
    /// Its page has room for what stands at the right of it.
    pub roomy: Cell<bool>,
    /// The branch just came, and the field of the new thread is to get the keys.
    pub brought: bool,
}

/// What the page of a pull request shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PullTab {
    #[default]
    Summary,
    Timeline,
    Code,
    /// Only while the user wants guides.
    Guide,
    Checks,
    /// Only where the server has them.
    Artifacts,
}

impl PullTab {
    pub const ALL: [Self; 6] =
        [Self::Summary, Self::Timeline, Self::Code, Self::Guide, Self::Checks, Self::Artifacts];
}

/// What is only done after a second press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Armed {
    Merge,
    Auto,
    Approve,
    /// The same from the menu.
    MergeNow,
    AutoNow,
    Close,
    CloseSaying,
    Branch,
    Revert,
    Runs,
}

/// Where a thread about the pull request works.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    /// It only reads, wherever the project is.
    Ask,
    /// On the branch, in a worktree.
    Work,
    /// On the branch, in the folder of the project.
    Here,
}

impl Pulls {
    /// Why the changes that are shown are missing.
    pub fn failed(&self) -> Option<&Failure> {
        if self.commit.is_some() { self.commit_failed.as_ref() } else { self.files_failed.as_ref() }
    }

    /// The answer that is being written to a discussion.
    pub fn answer(&self, discussion: &str) -> Option<&TextEdit> {
        self.answering.iter().find(|it| it.0 == discussion).map(|it| &it.1)
    }

    /// What is known of it, once it is.
    pub fn known(&self) -> Option<&PullDetail> {
        self.detail.as_ref()?.as_ref().ok()
    }
}

impl App {
    /// Shows a pull request beside the list.
    pub fn view_pull(&mut self, project: ProjectId, number: u64) {
        self.keep_viewed_pull();
        let mut before = std::mem::take(&mut self.pulls);
        let desk = before.desk.next(before.viewing.is_some_and(|it| it.0 == project));
        self.pulls = Pulls {
            viewing: Some((project, number)),
            files: self.unfolded_review(),
            commit_files: self.unfolded_review(),
            desk,
            no_bots: before.no_bots,
            no_settled: before.no_settled,
            ..Pulls::default()
        };
        self.take_pull_up();
        let of = LinkKey { project, issue: false, number };
        let ahead = self.pull_ahead(of);
        if let (false, Some(link)) = (self.is_ahead(of, ahead.as_ref().map(|it| it.0)), &self.link) {
            link.pull_detail(project, number);
        }
        (self.guides.listed, self.guides.details) = (false, false);
        self.guides.open.clear();
        self.look_at_guide();
        if let Some((_, detail)) = ahead {
            self.pulls.detail = Some(Ok(detail));
            self.place_pull_detail();
        }
    }

    /// What is known of the one in sight is kept for when it is opened again. The forge is asked then all the same.
    fn keep_viewed_pull(&mut self) {
        self.put_begun_by();
        if let (Some((project, number)), Some(Ok(detail))) = (self.pulls.viewing, self.pulls.detail.take()) {
            self.keep_pull_ahead(LinkKey { project, issue: false, number }, detail, 0);
        }
    }

    /// Who reads the changes of others wants to see all of them.
    fn unfolded_review(&self) -> Review {
        let mut review = self.new_review();
        review.fold_new(false);
        review.hide_space(self.settings.hides_space);
        review.sees_excerpts();
        review
    }

    /// Whether lines that differ only in spaces are left out, of all changes and of those of one commit.
    pub fn hide_pull_space(&mut self, hide: bool) {
        self.pulls.files.hide_space(hide);
        self.pulls.commit_files.hide_space(hide);
    }

    /// The one in sight, as it was seen last.
    pub fn viewed_pull(&self) -> Option<&Pull> {
        let (project, number) = self.pulls.viewing?;
        self.known_pull(project, number)
    }

    /// What is known of any, whether it is in sight or not.
    pub fn known_pull(&self, project: ProjectId, number: u64) -> Option<&Pull> {
        let viewed = self.pulls.known().filter(|_| self.pulls.viewing == Some((project, number)));
        let viewed = viewed.and_then(|it| it.pull.as_deref());
        // That of the thread is known before anything was asked about it.
        let own = self.shown_pull().filter(|it| it.number == number && self.project() == Some(project));
        let listed = self.pull_list.pull(project, number);
        let found = own.into_iter().chain(listed).chain(viewed).max_by_key(|it| it.updated);
        found.or_else(|| match &self.kept_link(LinkKey { project, issue: false, number })?.item {
            LinkedItem::Pull(it) => Some(&**it),
            LinkedItem::Issue(_) => None,
        })
    }

    pub fn leave_pull(&mut self) {
        self.keep_viewed_pull();
        (self.pulls.viewing, self.pulls.desk.large) = (None, false);
    }

    /// Asks again for all that is known of it.
    pub fn refresh_pull(&mut self) {
        let Some((project, number)) = self.pulls.viewing else { return };
        if self.pulls.detail.as_ref().is_some_and(Result::is_err) {
            self.pulls.detail = None;
        }
        if let Some(link) = &self.link {
            link.pull_detail(project, number);
        }
        self.look_at_pulls();
    }

    fn is_in_sight(&self, project: ProjectId, number: u64) -> bool {
        self.pulls.viewing == Some((project, number))
    }

    pub fn pull_detail_known(
        &mut self,
        project: ProjectId,
        number: u64,
        result: Result<PullDetail, Failure>,
    ) {
        let of = LinkKey { project, issue: false, number };
        self.heard_ahead(of);
        if let Ok(detail) = &result {
            self.own_pull_known(project, number, detail);
        }
        if !self.is_in_sight(project, number) {
            match result {
                Ok(detail) => self.keep_pull_ahead(of, detail, (self.clock)()),
                Err(_) => self.is_no_such(of),
            }
            return;
        }
        // What is there says more than that it could not be read again.
        match result {
            Err(failure) if self.pulls.known().is_some() => self.problem = Some(failure),
            result => self.pulls.detail = Some(result),
        }
        if self.pulls.approval == Approval::Given {
            self.pulls.approval = Approval::None;
        }
        self.place_pull_detail();
    }

    /// What is known of the one in sight goes where it belongs.
    fn place_pull_detail(&mut self) {
        if self.guide_now().is_none() {
            self.look_at_guide();
        }
        self.place_talks();
        self.place_ticks();
        self.look_at_check();
        self.look_at_artifacts();
        self.look_at_kinds();
        self.follow_originals(On::Pull);
    }

    /// Where there is room for it, the page says what the changed lines are for.
    pub fn look_at_kinds(&mut self) {
        let shown = self.pulls.desk.large || self.pulls.roomy.get();
        let some = self.pulls.known().is_some_and(|it| it.files > 0);
        let Some(of) = self.pulls.viewing.filter(|_| shown && some) else { return };
        if let Some(updated) = self.viewed_pull().map(|it| it.updated) {
            self.want_kinds(of, updated);
        }
    }

    /// The talks stand below their lines in the changes, too.
    pub fn place_talks(&mut self) {
        let Some(known) = self.pulls.known() else { return };
        let talk = |it: &Discussion| Talk {
            id: it.id.clone(),
            path: it.path.clone(),
            removed: it.removed,
            line: it.line,
        };
        let talks = known.discussions.iter().map(talk).collect();
        self.pulls.files.set_talks(talks);
    }

    pub fn show_pull_tab(&mut self, tab: PullTab) {
        (self.pulls.tab, self.pulls.scrolled) = (tab, false);
        match tab {
            PullTab::Code if !self.pulls.files_asked => self.look_at_pull_files(),
            PullTab::Guide => {
                if !self.pulls.files_asked {
                    self.look_at_pull_files();
                }
                self.look_at_guide();
                self.cut_guide();
            }
            PullTab::Checks => self.look_at_check(),
            PullTab::Artifacts => self.look_at_artifacts(),
            _ => {}
        }
    }

    /// The page was scrolled this far, of so much that there is.
    pub fn scrolled_pull(&mut self, at: f32, most: f32) {
        self.pulls.scrolled = if self.pulls.scrolled { at > 0.0 } else { at > PASSED && most > ENOUGH };
    }

    /// Asks what it changes, as it is now.
    pub fn look_at_pull_files(&mut self) {
        self.pulls.seen = self.viewed_pull().map(|it| it.head.clone());
        if let (Some((project, number)), Some(link)) = (self.pulls.viewing, &self.link) {
            link.pull_diff(project, number, None);
            self.pulls.files_asked = true;
        }
    }

    /// The same for what could not be read.
    pub fn read_pull_files_again(&mut self) {
        match self.pulls.commit.take() {
            Some(commit) => self.show_pull_commit(Some(commit)),
            None => {
                self.pulls.files_failed = None;
                self.look_at_pull_files();
            }
        }
    }

    /// The commit that a merge and a review are of: the one the user looked at.
    pub fn seen_head(&self) -> Option<String> {
        self.pulls.seen.clone().filter(|it| !it.is_empty()).or(self.viewed_pull().map(|it| it.head.clone()))
    }

    /// Shows what one commit changes, or again all of it.
    pub fn show_pull_commit(&mut self, commit: Option<String>) {
        self.show_pull_tab(PullTab::Code);
        if self.pulls.commit == commit {
            return;
        }
        self.pulls.commit.clone_from(&commit);
        self.pulls.commit_failed = None;
        self.pulls.commit_files = self.unfolded_review();
        self.pulls.commit_files.hide_space(self.pulls.files.ignores_space());
        if let (Some(commit), Some((project, number)), Some(link)) = (commit, self.pulls.viewing, &self.link)
        {
            link.pull_diff(project, number, Some(commit));
        }
    }

    pub fn pull_diff_known(
        &mut self,
        project: ProjectId,
        number: u64,
        commit: Option<&str>,
        found: Result<Changes, Failure>,
    ) {
        let other = commit.is_some() && self.pulls.commit.as_deref() != commit;
        if !self.is_in_sight(project, number) || other {
            return;
        }
        let pulls = &mut self.pulls;
        let (files, failed) = match commit {
            Some(_) => (&mut pulls.commit_files, &mut pulls.commit_failed),
            None => (&mut pulls.files, &mut pulls.files_failed),
        };
        match found {
            Ok(changes) => {
                files.show(Some(changes));
                *failed = None;
                self.cut_guide();
                self.place_ticks();
            }
            Err(failure) => *failed = Some(failure),
        }
    }

    /// The commit whose changes are shown.
    fn shown_commit(&self) -> Option<String> {
        self.pulls.commit.clone().or_else(|| self.seen_head())
    }

    /// Asks for a file as a whole, to show more of it than the lines around its changes.
    pub fn fetch_pull_file(&mut self, path: &str) {
        if let (Some((project, number)), Some(commit), Some(link)) =
            (self.pulls.viewing, self.shown_commit(), &self.link)
        {
            link.pull_file(project, number, commit, path.to_owned());
        }
    }

    /// Shows more of it, or says why there is no more.
    pub fn pull_text_known(&mut self, commit: &str, path: &str, found: &Result<Option<String>, Failure>) {
        if self.shown_commit().as_deref() != Some(commit) {
            return;
        }
        let texts = self.texts(self.language.as_deref());
        let files = match self.pulls.commit {
            Some(_) => &mut self.pulls.commit_files,
            None => &mut self.pulls.files,
        };
        let text = found.as_ref().ok().and_then(|it| it.as_deref());
        if files.set_text(path, text) {
            let about = match found {
                Ok(Some(_)) => Some(texts.file_moved_on.to_owned()),
                Ok(None) => None,
                Err(failure) => Some(reason::said(failure, texts)),
            };
            self.say(texts.no_more_context.to_owned(), about, Tone::Warning);
        }
    }

    /// Shows a file of the changes, once they are there.
    pub fn seek_file(&mut self, path: String) {
        self.show_pull_commit(None);
        self.pulls.seeks = Some(path);
    }

    /// Goes to the file that is looked for. Is called whenever something changed.
    pub fn seek_in_pull(&mut self, tx: &mut Tx) {
        if self.pulls.seeks.is_none() || self.pulls.files.totals().is_none() {
            return;
        }
        let path = self.pulls.seeks.take();
        let place = self.pulls.files.files().position(|it| Some(it.0) == path.as_deref());
        if let Some(place) = place {
            self.pulls.files.go_to(place, tx);
        }
    }

    /// Whether what is written makes a review. Only an approval may say nothing.
    pub fn can_send_review(&self) -> bool {
        let said = !self.pulls.summary.text.trim().is_empty() || !self.pulls.files.comments().is_empty();
        self.pulls.sent.is_none() && (said || self.pulls.verdict == Verdict::Approve)
    }

    /// Sends the comments on the lines with the summary, as of the commit that was looked at.
    pub fn send_review(&mut self) {
        let Some((project, number)) = self.pulls.viewing.filter(|_| self.can_send_review()) else { return };
        let (Some(head), Some(link)) = (self.seen_head(), &self.link) else { return };
        let remarks = self.pulls.files.comments().into_iter().map(|it| LineRemark {
            path: it.path,
            removed: it.removed,
            from: it.from,
            to: it.to,
            text: it.text,
        });
        let body = self.pulls.summary.text.trim().to_owned();
        link.review_pull(project, number, head, self.pulls.verdict, body, remarks.collect());
        self.pulls.sent = Some((self.pulls.files.comments(), self.pulls.summary.text.clone()));
    }

    pub fn reviewed(&mut self, project: ProjectId, number: u64, done: Result<(), Failure>) {
        if !self.is_in_sight(project, number) {
            let of = LinkKey { project, issue: false, number };
            self.sent_unseen(of, |it| it.reviewed(done.is_err()));
            self.problem = done.err().or(self.problem.take());
            return;
        }
        let sent = self.pulls.sent.take();
        if std::mem::take(&mut self.pulls.approval) == Approval::Sending {
            // What was begun meanwhile is still to be sent.
            match done {
                Ok(()) => {
                    self.pulls.approval = Approval::Given;
                    self.put_away(Notice::Reviewed);
                }
                Err(failure) => self.problem = Some(failure),
            }
            self.refresh_pull();
            return;
        }
        match done {
            // What was written meanwhile is still to be sent.
            Ok(()) => {
                let (gone, summary) = sent.unwrap_or_default();
                let mut left = self.pulls.files.comments();
                left.retain(|it| !gone.contains(it));
                self.pulls.composing &= !left.is_empty() || self.pulls.summary.text != summary;
                self.pulls.files.set_comments(left);
                if self.pulls.summary.text == summary {
                    self.pulls.summary = TextEdit::new("");
                }
            }
            // What was written stays, to be sent again.
            Err(failure) => self.problem = Some(failure),
        }
        self.refresh_pull();
    }

    /// Opens the field for an answer under a discussion. Those begun under others stay.
    pub fn answer_discussion(&mut self, discussion: String, tx: &mut Tx) {
        tx.focus_when_shown(remarks::field(&discussion), false);
        if self.pulls.answer(&discussion).is_none() {
            self.pulls.answering.push((discussion, TextEdit::new("")));
        }
    }

    pub fn discussion_answer(&mut self, discussion: &str) -> &mut TextEdit {
        let pulls = &mut self.pulls;
        let found = pulls.answering.iter_mut().find(|it| it.0 == discussion);
        found.map_or(&mut pulls.no_answer, |it| &mut it.1)
    }

    /// Closes the field again, unless something is on its way. Says whether it did.
    pub fn drop_answer(&mut self, discussion: &str) -> bool {
        let there = self.pulls.discussing.is_none() && self.pulls.answer(discussion).is_some();
        if there {
            self.pulls.answering.retain(|it| it.0 != discussion);
        }
        there
    }

    /// Sends what is to be done with a discussion of the pull request on its page.
    pub fn discuss(&mut self, discussion: String, act: Discussing) {
        if self.pulls.discussing.is_some() {
            return;
        }
        let (Some((project, number)), Some(link)) = (self.pulls.viewing, &self.link) else { return };
        link.discuss(project, number, discussion.clone(), act);
        // Whoever settles it there still sees it.
        let part = inline::part(&discussion);
        if !self.pulls.desk.is_open(&part, false) {
            self.pulls.desk.turn(&part);
        }
        self.pulls.discussing = Some(discussion);
    }

    pub fn send_answer(&mut self, discussion: &str) {
        let Some(said) = self.pulls.answer(discussion) else { return };
        let said = said.text.trim().to_owned();
        if !said.is_empty() {
            self.discuss(discussion.to_owned(), Discussing::Answer(said));
        }
    }

    pub fn discussed(
        &mut self,
        project: ProjectId,
        number: u64,
        discussion: &str,
        act: &Discussing,
        done: Result<(), Failure>,
    ) {
        if !self.is_in_sight(project, number) {
            if let (Discussing::Answer(said), Ok(())) = (act, &done) {
                let of = LinkKey { project, issue: false, number };
                self.sent_unseen(of, |it| it.answered(discussion, said));
            }
            self.problem = done.err().or(self.problem.take());
            return;
        }
        self.pulls.discussing = None;
        match done {
            Ok(()) => {
                if let Discussing::Answer(said) = act {
                    self.pulls.answering.retain(|it| it.0 != discussion || it.1.text.trim() != said);
                }
                self.refresh_pull();
            }
            Err(failure) => self.problem = Some(failure),
        }
    }

    /// Gives the pull request on its page the name, or takes it away.
    pub fn edit_pull(&mut self, facet: PullFacet, name: String, on: bool) {
        if self.pulls.editing {
            return;
        }
        let (Some((project, number)), Some(link)) = (self.pulls.viewing, &self.link) else { return };
        link.edit_pull(project, number, PullEdit { facet, name, on });
        self.pulls.editing = true;
        // One milestone only, so the choice is made.
        if facet == PullFacet::Milestone {
            self.pulls.desk.choosing = None;
        }
    }

    pub fn pull_edited(&mut self, project: ProjectId, number: u64, done: Result<(), Failure>) {
        if !self.is_in_sight(project, number) {
            return;
        }
        self.pulls.editing = false;
        match done {
            Ok(()) => self.refresh_pull(),
            Err(failure) => self.problem = Some(failure),
        }
    }

    /// Merges the pull request on its page, lets it be merged by itself, or brings its branch up to date.
    pub fn merge_on_page(&mut self, act: MergeAct) {
        if self.pulls.merging.is_some() {
            return;
        }
        let (Some((project, number)), Some(link)) = (self.pulls.viewing, &self.link) else { return };
        let Some(head) = self.seen_head() else { return };
        link.merge_on_page(project, number, head, act);
        self.pulls.merging = Some(act);
    }

    pub fn merged_on_page(
        &mut self,
        project: ProjectId,
        number: u64,
        act: MergeAct,
        done: Result<(), Failure>,
    ) {
        let merged = matches!(act, MergeAct::Merge { .. }).then_some(PullState::Merged);
        self.quick_done((project, number), merged, &done);
        if !self.is_in_sight(project, number) {
            return;
        }
        self.pulls.merging = None;
        if let Err(failure) = done {
            self.problem = Some(failure);
            return;
        }
        // Its page stays until the user leaves it.
        if let MergeAct::Merge { .. } = act {
            self.change_pull(project, number, |it| it.state = PullState::Merged);
        }
        self.refresh_pull();
    }

    /// Shows at once what came of something, before the forge is asked again.
    fn change_pull(&mut self, project: ProjectId, number: u64, change: impl Fn(&mut Pull)) {
        self.pull_list.change(project, number, &change);
        let detail = self.pulls.detail.as_mut().and_then(|it| it.as_mut().ok());
        if let Some(pull) = detail.and_then(|it| it.pull.as_mut()) {
            change(pull);
        }
    }

    /// Does anything else with the pull request on its page.
    pub fn act_on_pull(&mut self, act: PullAct) {
        if self.pulls.acting.is_some() {
            return;
        }
        let (Some((project, number)), Some(link)) = (self.pulls.viewing, &self.link) else { return };
        link.act_on_page(project, number, act.clone());
        self.pulls.acting = Some(act);
    }

    pub fn pull_acted(&mut self, project: ProjectId, number: u64, act: &PullAct, done: Result<(), Failure>) {
        let state = match act {
            PullAct::Close { .. } => Some(PullState::Closed),
            PullAct::Reopen { .. } | PullAct::Ready => Some(PullState::Open),
            _ => None,
        };
        self.quick_done((project, number), state, &done);
        if !self.is_in_sight(project, number) {
            if done.is_ok() {
                self.sent_unseen(LinkKey { project, issue: false, number }, |it| match act {
                    PullAct::Comment { body } | PullAct::Close { body } | PullAct::Reopen { body } => {
                        it.commented(body);
                    }
                    PullAct::Rename { title } => it.saved(&Field::Title, title),
                    PullAct::Describe { body } => it.saved(&Field::Body, body),
                    PullAct::Reword { remark, body } => it.saved(&Field::Remark(remark.clone()), body),
                    _ => {}
                });
            }
            self.problem = done.err().or(self.problem.take());
            return;
        }
        if let PullAct::Seen { path, seen } = act {
            self.pull_file_ticked(path, *seen, done.is_err());
            self.problem = done.err().or(self.problem.take());
            return;
        }
        self.pulls.acting = None;
        if let Err(failure) = done {
            self.problem = Some(failure);
            self.pulls.desk.not_saved();
            // It may have been done in part, or somebody else was faster.
            self.refresh_pull();
            return;
        }
        match act {
            PullAct::Comment { body } => self.commented(body),
            PullAct::Close { body } | PullAct::Reopen { body } => {
                if !body.is_empty() {
                    self.commented(body);
                }
                let closed = matches!(act, PullAct::Close { .. });
                let state = if closed { PullState::Closed } else { PullState::Open };
                self.change_pull(project, number, |it| it.state = state);
            }
            PullAct::Ready => self.change_pull(project, number, |it| it.state = PullState::Open),
            PullAct::Draft => self.change_pull(project, number, |it| it.state = PullState::Draft),
            PullAct::Rename { title } => {
                self.pulls.desk.saved(&Field::Title, title);
                self.change_pull(project, number, |it| it.title.clone_from(title));
            }
            PullAct::Describe { body } => {
                self.pulls.desk.saved(&Field::Body, body);
                if let Some(Ok(detail)) = &mut self.pulls.detail {
                    detail.body.clone_from(body);
                }
            }
            PullAct::Reword { remark, body } => {
                self.pulls.desk.saved(&Field::Remark(remark.clone()), body);
            }
            PullAct::Maintainers { may } => {
                if let Some(Ok(detail)) = &mut self.pulls.detail {
                    detail.can.maintainers = Some(*may);
                }
            }
            PullAct::Revert => {
                self.put_away(Notice::Reverted);
                self.refresh_pulls();
            }
            PullAct::React { .. }
            | PullAct::Rerun { .. }
            | PullAct::DeleteBranch
            | PullAct::AllowRuns
            | PullAct::Seen { .. } => {}
        }
        self.refresh_pull();
    }

    /// What was written since then stays.
    fn commented(&mut self, body: &str) {
        if self.pulls.comment.text.trim() == body {
            (self.pulls.comment, self.pulls.composing) = (TextEdit::new(""), false);
        }
    }

    /// Whether this waits for its second press.
    pub fn pull_armed(&self, it: Armed) -> bool {
        self.pulls.armed.is_some_and(|(armed, at)| armed == it && (self.clock)().saturating_sub(at) < SURE)
    }

    /// The first press only asks. Says whether this was the second.
    pub fn arm_pull(&mut self, it: Armed, tx: &mut Tx) -> bool {
        if self.pull_armed(it) {
            if self.pulls.armed.is_some_and(|(_, at)| (self.clock)().saturating_sub(at) < TWICE) {
                return false;
            }
            self.pulls.armed = None;
            return true;
        }
        self.pulls.armed = Some((it, (self.clock)()));
        tx.wake_after(Duration::from_millis(SURE));
        false
    }

    pub fn pull_copied(&self, whole: &str) -> bool {
        let copied = self.pulls.copied.as_ref();
        copied.is_some_and(|it| it.0 == whole && (self.clock)().saturating_sub(it.1) < COPIED)
    }

    pub fn copy_from_pull(&mut self, whole: String, tx: &mut Tx) {
        tx.copy(whole.clone());
        self.pulls.copied = Some((whole, (self.clock)()));
        tx.wake_after(Duration::from_millis(COPIED));
    }

    pub fn pull_summary(&mut self) -> &mut TextEdit {
        &mut self.pulls.summary
    }

    pub fn pull_comment(&mut self) -> &mut TextEdit {
        &mut self.pulls.comment
    }

    pub fn send_pull_comment(&mut self) {
        let body = self.pulls.comment.text.trim().to_owned();
        if !body.is_empty() {
            self.act_on_pull(PullAct::Comment { body });
        }
    }

    /// The comments on its changes go into the field of a new thread of the project. The user sends them.
    pub fn pull_comments_to_agent(&mut self, texts: &'static crucible_kit::Texts) {
        let comments = self.pulls.files.comments();
        let Some((project, number)) = self.pulls.viewing.filter(|_| !comments.is_empty()) else { return };
        let asked = texts.pull_comments_for_agent.replacen("{}", &number.to_string(), 1);
        let written = format!("{asked}\n\n{}", crucible_diff::message(&comments, texts));
        self.pulls.files.set_comments(Vec::new());
        if self.pull_beside_chat() {
            return self.add_below(&written);
        }
        self.new_thread(Some(project));
        *self.draft_mut() = TextEdit::new(&written);
    }

    pub fn list_on_page(&mut self, listed: Listed) {
        self.listed = Some(listed);
        self.look_at_history();
        self.look_at_names();
        self.look_at_releases();
        self.look_at_runs();
    }

    /// Asks for the log of the check in sight, if it has one and it is not known yet.
    pub fn look_at_check(&mut self) {
        if self.pulls.tab != PullTab::Checks {
            return;
        }
        let url = crate::pull_page::chosen_check(self).filter(|it| crate::pull_page::has_log(it));
        let Some(url) = url.and_then(|it| it.url.clone()) else {
            self.pulls.log = None;
            return;
        };
        if self.pulls.log.as_ref().is_none_or(|it| it.0 != url) {
            self.read_log(url);
        }
    }

    pub fn read_log(&mut self, url: String) {
        if let (Some((project, _)), Some(link)) = (self.pulls.viewing, &self.link) {
            link.check_log(project, url.clone());
            self.pulls.log = Some((url, None));
        }
    }

    pub fn show_check(&mut self, name: String) {
        (self.pulls.check, self.pulls.whole_log) = (Some(name), false);
        self.show_pull_tab(PullTab::Checks);
    }

    pub fn log_known(&mut self, url: &str, log: Result<String, Failure>) {
        if let Some(it) = self.pulls.log.as_mut().filter(|it| it.0 == url) {
            it.1 = Some(log);
        }
    }

    /// Puts for a new thread of the project what failed into its field, for an agent to find out why. The user sends it.
    pub(crate) fn hand_over(&mut self, written: &str, tx: &mut Tx) {
        self.new_thread(self.project());
        *self.draft_mut() = TextEdit::new(written);
        self.write(tx);
    }

    /// The same about the pull request on its page, where the thread is to work.
    pub fn hand_pull_over(&mut self, start: Start, write: impl Fn(&About) -> String, tx: &mut Tx) {
        if self.pulls.starting.is_some() {
            return;
        }
        let (Some((project, number)), Some(pull)) = (self.pulls.viewing, self.viewed_pull()) else { return };
        let written = write(&About { pull, detail: self.pulls.known() });
        if self.pull_beside_chat() && !written.is_empty() {
            return self.tell_chat(&written, tx);
        }
        let there = self.thread_on(&pull.branch).filter(|_| start == Start::Work);
        if let Some(thread) = there {
            self.go_to(thread);
            if !written.is_empty() {
                self.write_again(written, Vec::new());
            }
            return self.write(tx);
        }
        if start == Start::Ask {
            self.new_thread(Some(project));
            *self.draft_mut() = TextEdit::new(&written);
            return self.write(tx);
        }
        let Some(link) = &self.link else { return };
        link.take_pull(project, number, start == Start::Here);
        self.pulls.starting = Some((start, written));
    }

    /// Its branch is here now, so a thread can work on it.
    pub fn pull_taken(&mut self, project: ProjectId, number: u64, taken: Result<String, Failure>) {
        if self.checked_out(project, number, &taken) {
            return;
        }
        if !self.is_in_sight(project, number) {
            return;
        }
        let Some((start, written)) = self.pulls.starting.take() else { return };
        let branch = match taken {
            Ok(branch) => branch,
            Err(failure) => {
                self.problem = Some(failure);
                return;
            }
        };
        // Who went on to something else meanwhile stays there.
        if self.beside_list() != Some(On::Pull) && !self.pull_beside_chat() {
            return;
        }
        self.new_thread(Some(project));
        self.start_on((start == Start::Work).then_some(branch));
        self.pulls.brought = true;
        if !written.is_empty() {
            *self.draft_mut() = TextEdit::new(&written);
        }
    }

    /// The thread that works on the branch of a pull request, rather one that is not put away.
    pub fn thread_on(&self, branch: &str) -> Option<ThreadId> {
        let project = self.pulls.viewing?.0;
        let on = |it: &&crucible_proto::Thread| {
            it.project == Some(project) && it.branch.as_deref() == Some(branch)
        };
        let found = self.state.threads.values().filter(on);
        found.max_by_key(|it| (it.state == ThreadState::Active, it.updated)).map(|it| it.id)
    }
}

/// Whether the address leads to a job of a workflow, of a pipeline on GitLab or to a build on Azure DevOps, which
/// have a log.
pub(crate) fn is_job(url: &str) -> bool {
    let actions = url.contains("/actions/runs/") && (url.contains("/job/") || url.contains("/jobs/"));
    let others = ["/-/jobs/", "/_build/results?"].iter().any(|it| url.contains(it));
    url.starts_with("https://") && (actions || others)
}

/// The end of a log, and a button that gives it to an agent.
pub(crate) fn log_view(log: Option<&Result<String, Failure>>, asked: String, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let body = match log {
        None => row().key("waiting").child(working(look, theme.muted)),
        Some(Err(failure)) => hint(&reason::said(failure, texts), look).px(0.0),
        Some(Ok(log)) if log.trim().is_empty() => hint(texts.log_empty, look).px(0.0),
        Some(Ok(log)) => {
            let written = text(log.clone()).key("text").font(font::CODE).color(theme.text).selectable(true);
            let lines = col().key("lines").w_full().px(10.0).py(10.0).child(written);
            let lines = lines.max_h(320.0).scroll(rune::ScrollSpec::stick_bottom());
            let written = format!("{asked}\n\n```text\n{}\n```\n", log.trim_end());
            let fix = button(look, texts.fix_with_agent, true, true, move |app: &mut App, tx: &mut Tx| {
                app.hand_over(&written, tx);
            })
            .key("fix")
            .help(texts.fix_with_agent_why);
            let copy = {
                let log = log.clone();
                button(look, texts.copy, false, true, move |_: &mut App, tx: &mut Tx| tx.copy(log.clone()))
                    .key("copy")
            };
            col()
                .key("found")
                .w_full()
                .gap(8.0)
                .child(lines.radius(size::CONTROL_RADIUS).fill(theme.field).border(1.0, theme.line))
                .child(row().key("buttons").gap(8.0).child(fix).child(copy))
        }
    };
    col().key("log").w_full().pl(size::ICON + 8.0).child(body)
}

/// What somebody wrote there. Others may have written it, so only pages of the web open from it.
pub(crate) fn written(key: &str, said: &str, style: MarkdownStyle, look: &Look) -> Markdown {
    let ink = look.theme.t.info_foreground;
    let web = |url: &str| url.starts_with("https://") || url.starts_with("http://");
    look.markdown(said)
        .key(format!("md-{key}"))
        .style(style)
        .link_targets(web)
        // The line is only there under the pointer.
        .link_style(move |_| {
            let rest = Span::default().color(ink).underline(Color::TRANSPARENT);
            Some((rest, LinkPaint::new().underline(ink)))
        })
        .on_link_tx(move |app: &mut App, url, tx: &mut Tx| {
            if web(url) {
                app.follow_address(url.to_owned(), tx);
            }
        })
}
