//! One pull request beside the list of them: what is known of it, and what the user does with it.

use std::collections::HashSet;
use std::time::Duration;

use crucible_diff::Review;
use crucible_kit::{Look, button, working};
use crucible_proto::{
    Changes, Discussing, Failure, LineRemark, MergeAct, Merging, ProjectId, Pull, PullAct, PullDetail,
    PullEdit, PullFacet, PullOptions, PullState, Remark, Reviewed, ThreadId, ThreadState, Time, Verdict,
};
use crucible_theme::{font, size};
use rune::{El, TextEdit, Tx, col, row, text};
use rune_kit::{Markdown, MarkdownStyle, MenuState};

use crate::app::App;
use crate::overview;
use crate::project::{Listed, hint};
use crate::pull_page::asks::About;
use crate::reason;

/// How long a press waits for the second one that confirms it, and how long it says that something was copied.
const SURE: Time = 3_000;
const COPIED: Time = 2_000;
/// From how far down on the name of the pull request is out of sight, and how much there has to be below. The head
/// gets lower then, and without this much it would grow back at once.
const PASSED: f32 = 24.0;
const ENOUGH: f32 = 160.0;

#[derive(Default)]
pub struct Pulls {
    /// The one in sight, and what of it.
    pub viewing: Option<(ProjectId, u64)>,
    pub detail: Option<Result<PullDetail, Failure>>,
    pub tab: PullTab,
    /// It has all of the page, without the list.
    pub large: bool,
    /// How wide the user made it.
    pub wide: Option<f32>,
    pub scrolled: bool,
    /// What it changes, and the user's comments on it.
    pub files: Review,
    files_asked: bool,
    pub files_failed: Option<Failure>,
    /// The newest commit when the changes were asked for. A review and a merge are of this one.
    pub seen: Option<String>,
    /// What one of its commits changes, in place of all of it.
    pub commit: Option<String>,
    pub commit_files: Review,
    /// The file to go to once the changes are there.
    seeks: Option<String>,
    /// The review that is being written, beside the comments on the lines.
    pub verdict: Verdict,
    pub summary: TextEdit,
    pub sending: bool,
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
    /// What was folded or unfolded against how it is at first.
    pub turned: HashSet<String>,
    /// Remarks of programs are left out, and what is settled or was set aside.
    pub no_bots: bool,
    pub no_settled: bool,
    /// The oldest come first, among the comments and in the timeline.
    pub oldest: bool,
    pub oldest_event: bool,
    /// How many more times ten comments are shown.
    pub further: usize,
    /// The discussion that is being answered, and the answer.
    pub answering: Option<(String, TextEdit)>,
    /// The discussion whose change is on its way.
    pub discussing: Option<String>,
    /// Who and what pull requests of the project can be given, once asked.
    pub options: Option<Result<PullOptions, Failure>>,
    /// What of the pull request is being chosen, and what is looked for among it.
    pub choosing: Option<PullFacet>,
    pub looks_for: TextEdit,
    /// The line of the list that the keys are on.
    pub line: usize,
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
    /// What is being written anew, and whether it is shown as it will look.
    pub writing: Option<(Field, TextEdit)>,
    pub preview: bool,
    /// The remark that gets a reaction.
    pub reacting: Option<String>,
    copied: Option<(String, Time)>,
    pub menus: [MenuState; 5],
    /// What stands behind its base is explained.
    pub behind: bool,
    /// Its branch is being brought here, and what the thread on it is told.
    pub starting: Option<(Start, String)>,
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
    Checks,
}

impl PullTab {
    pub const ALL: [Self; 4] = [Self::Summary, Self::Timeline, Self::Code, Self::Checks];
}

/// What is only done after a second press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Armed {
    Merge,
    Auto,
    /// The same from the menu.
    MergeNow,
    AutoNow,
    Close,
    CloseSaying,
    Branch,
}

/// A text of the pull request that can be written anew.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Field {
    Title,
    Body,
    Remark(String),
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
    /// What is known of it, once it is.
    pub fn known(&self) -> Option<&PullDetail> {
        self.detail.as_ref()?.as_ref().ok()
    }

    /// Whether a part is unfolded that is so at first or not.
    pub fn is_open(&self, part: &str, at_first: bool) -> bool {
        self.turned.contains(part) != at_first
    }

    pub fn turn(&mut self, part: &str) {
        if !self.turned.remove(part) {
            self.turned.insert(part.to_owned());
        }
    }
}

impl App {
    /// Shows a pull request beside the list.
    pub fn view_pull(&mut self, project: ProjectId, number: u64) {
        let before = std::mem::take(&mut self.pulls);
        // Who and what one can choose of is the same in the whole project.
        let options = before.options.filter(|_| before.viewing.is_some_and(|it| it.0 == project));
        self.pulls = Pulls {
            viewing: Some((project, number)),
            files: self.unfolded_review(),
            commit_files: self.unfolded_review(),
            options,
            large: before.large,
            wide: before.wide,
            no_bots: before.no_bots,
            no_settled: before.no_settled,
            ..Pulls::default()
        };
        if let Some(link) = &self.link {
            link.pull_detail(project, number);
        }
    }

    /// Who reads the changes of others wants to see all of them.
    fn unfolded_review(&self) -> Review {
        let mut review = self.new_review();
        review.fold_new(false);
        review
    }

    /// The one in sight, as it was seen last.
    pub fn viewed_pull(&self) -> Option<&Pull> {
        let (project, number) = self.pulls.viewing?;
        let own = self.pulls.known().and_then(|it| it.pull.as_deref());
        own.into_iter().chain(self.pull_list.pull(project, number)).max_by_key(|it| it.updated)
    }

    pub fn leave_pull(&mut self) {
        (self.pulls.viewing, self.pulls.large) = (None, false);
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
        if !self.is_in_sight(project, number) {
            return;
        }
        // What is there says more than that it could not be read again.
        match result {
            Err(failure) if self.pulls.known().is_some() => self.problem = Some(failure),
            result => self.pulls.detail = Some(result),
        }
        self.look_at_check();
    }

    pub fn show_pull_tab(&mut self, tab: PullTab) {
        (self.pulls.tab, self.pulls.scrolled) = (tab, false);
        match tab {
            PullTab::Code if !self.pulls.files_asked => self.look_at_pull_files(),
            PullTab::Checks => self.look_at_check(),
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
        self.pulls.files_failed = None;
        match self.pulls.commit.take() {
            Some(commit) => self.show_pull_commit(Some(commit)),
            None => self.look_at_pull_files(),
        }
    }

    /// The commit that a merge and a review are of: the one the user looked at.
    fn seen_head(&self) -> Option<String> {
        self.pulls.seen.clone().filter(|it| !it.is_empty()).or(self.viewed_pull().map(|it| it.head.clone()))
    }

    /// Shows what one commit changes, or again all of it.
    pub fn show_pull_commit(&mut self, commit: Option<String>) {
        self.show_pull_tab(PullTab::Code);
        if self.pulls.commit == commit {
            return;
        }
        self.pulls.commit.clone_from(&commit);
        self.pulls.files_failed = None;
        self.pulls.commit_files = self.unfolded_review();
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
        match found {
            Ok(changes) => {
                let files =
                    if commit.is_some() { &mut self.pulls.commit_files } else { &mut self.pulls.files };
                files.show(Some(changes));
                self.pulls.files_failed = None;
            }
            Err(failure) => self.pulls.files_failed = Some(failure),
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
        !self.pulls.sending && (said || self.pulls.verdict == Verdict::Approve)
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
        self.pulls.sending = true;
    }

    pub fn reviewed(&mut self, project: ProjectId, number: u64, done: Result<(), Failure>) {
        if !self.is_in_sight(project, number) {
            return;
        }
        self.pulls.sending = false;
        match done {
            Ok(()) => {
                self.pulls.files.set_comments(Vec::new());
                self.pulls.summary = TextEdit::new("");
                self.pulls.composing = false;
            }
            // What was written stays, to be sent again.
            Err(failure) => self.problem = Some(failure),
        }
        self.refresh_pull();
    }

    /// Opens the field for an answer under a discussion.
    pub fn answer_discussion(&mut self, discussion: String, tx: &mut Tx) {
        let scope = format!("answer-{discussion}");
        self.pulls.answering = Some((discussion, TextEdit::new("")));
        tx.focus_when_shown_in(scope, "answer", false);
    }

    pub fn discussion_answer(&mut self) -> &mut TextEdit {
        &mut self.pulls.answering.get_or_insert_with(|| (String::new(), TextEdit::new(""))).1
    }

    /// Sends what is to be done with a discussion of the pull request on its page.
    pub fn discuss(&mut self, discussion: String, act: Discussing) {
        if self.pulls.discussing.is_some() {
            return;
        }
        let (Some((project, number)), Some(link)) = (self.pulls.viewing, &self.link) else { return };
        link.discuss(project, number, discussion.clone(), act);
        self.pulls.discussing = Some(discussion);
    }

    pub fn send_answer(&mut self) {
        let Some((discussion, said)) = &self.pulls.answering else { return };
        let said = said.text.trim().to_owned();
        if !said.is_empty() {
            self.discuss(discussion.clone(), Discussing::Answer(said));
        }
    }

    pub fn discussed(
        &mut self,
        project: ProjectId,
        number: u64,
        discussion: &str,
        done: Result<(), Failure>,
    ) {
        if !self.is_in_sight(project, number) {
            return;
        }
        self.pulls.discussing = None;
        match done {
            Ok(()) => {
                if self.pulls.answering.as_ref().is_some_and(|it| it.0 == discussion) {
                    self.pulls.answering = None;
                }
                self.refresh_pull();
            }
            Err(failure) => self.problem = Some(failure),
        }
    }

    /// Opens the choice of reviewers, assignees, labels or the milestone, or closes it.
    pub fn choose_facet(&mut self, facet: PullFacet) {
        if self.pulls.choosing == Some(facet) {
            self.pulls.choosing = None;
            return;
        }
        (self.pulls.choosing, self.pulls.looks_for, self.pulls.line) = (Some(facet), TextEdit::new(""), 0);
        if self.pulls.options.as_ref().is_none_or(Result::is_err)
            && let (Some((project, _)), Some(link)) = (self.pulls.viewing, &self.link)
        {
            self.pulls.options = None;
            link.pull_options(project);
        }
    }

    pub fn pull_options_known(&mut self, project: ProjectId, found: Result<PullOptions, Failure>) {
        if self.pulls.viewing.is_some_and(|it| it.0 == project) {
            self.pulls.options = Some(found);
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
            self.pulls.choosing = None;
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
        if !self.is_in_sight(project, number) {
            return;
        }
        self.pulls.acting = None;
        if let Err(failure) = done {
            self.problem = Some(failure);
            // It may have been done in part, or somebody else was faster.
            self.refresh_pull();
            return;
        }
        match act {
            PullAct::Comment { .. } => self.commented(),
            PullAct::Close { body } | PullAct::Reopen { body } => {
                if !body.is_empty() {
                    self.commented();
                }
                let closed = matches!(act, PullAct::Close { .. });
                let state = if closed { PullState::Closed } else { PullState::Open };
                self.change_pull(project, number, |it| it.state = state);
            }
            PullAct::Ready => self.change_pull(project, number, |it| it.state = PullState::Open),
            PullAct::Draft => self.change_pull(project, number, |it| it.state = PullState::Draft),
            PullAct::Rename { title } => {
                self.pulls.writing = None;
                self.change_pull(project, number, |it| it.title.clone_from(title));
            }
            PullAct::Describe { body } => {
                self.pulls.writing = None;
                if let Some(Ok(detail)) = &mut self.pulls.detail {
                    detail.body.clone_from(body);
                }
            }
            PullAct::Reword { .. } => self.pulls.writing = None,
            PullAct::React { .. } | PullAct::Rerun { .. } | PullAct::DeleteBranch => {}
        }
        self.refresh_pull();
    }

    fn commented(&mut self) {
        (self.pulls.comment, self.pulls.composing) = (TextEdit::new(""), false);
    }

    /// Whether this waits for its second press.
    pub fn pull_armed(&self, it: Armed) -> bool {
        self.pulls.armed.is_some_and(|(armed, at)| armed == it && (self.clock)().saturating_sub(at) < SURE)
    }

    /// The first press only asks. Says whether this was the second.
    pub fn arm_pull(&mut self, it: Armed, tx: &mut Tx) -> bool {
        if self.pull_armed(it) {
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

    /// Opens the field to write something anew.
    pub fn write_on_pull(&mut self, field: Field, now: &str) {
        (self.pulls.writing, self.pulls.preview) = (Some((field, TextEdit::new(now))), false);
    }

    pub fn pull_writing(&mut self) -> &mut TextEdit {
        &mut self.pulls.writing.get_or_insert_with(|| (Field::Body, TextEdit::new(""))).1
    }

    /// Only the description may be empty.
    pub fn can_save_pull_writing(&self) -> bool {
        let Some((field, words)) = &self.pulls.writing else { return false };
        self.pulls.acting.is_none() && (*field == Field::Body || !words.text.trim().is_empty())
    }

    pub fn save_pull_writing(&mut self) {
        if !self.can_save_pull_writing() {
            return;
        }
        let Some((field, words)) = &self.pulls.writing else { return };
        let body = words.text.clone();
        let act = match field {
            Field::Title => PullAct::Rename { title: body.trim().to_owned() },
            Field::Body => PullAct::Describe { body },
            Field::Remark(id) => PullAct::Reword { remark: id.clone(), body },
        };
        self.act_on_pull(act);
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
        self.new_thread(Some(project));
        *self.draft_mut() = TextEdit::new(&written);
    }

    pub fn show_issues(&mut self) {
        self.new_thread(self.in_front());
        self.list_on_page(Listed::Issues);
    }

    pub fn list_on_page(&mut self, listed: Listed) {
        self.listed = Some(listed);
        self.look_at_history();
        self.look_at_names();
        self.look_at_releases();
        self.look_at_runs();
        self.look_at_issues();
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
        if !self.beside_pulls() {
            return;
        }
        self.new_thread(Some(project));
        let apart = start == Start::Work;
        (self.apart, self.wished) = (apart, true);
        self.on_branch = apart.then_some(branch);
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

/// Whether the address leads to a job of a workflow, of a pipeline on GitLab or to a build on Azure DevOps or Bitbucket,
/// which have a log.
pub(crate) fn is_job(url: &str) -> bool {
    let actions = url.contains("/actions/runs/") && (url.contains("/job/") || url.contains("/jobs/"));
    let pipeline = url.starts_with("https://bitbucket.org/") && url.contains("/pipelines/");
    let others = ["/-/jobs/", "/_build/results?"].iter().any(|it| url.contains(it));
    url.starts_with("https://") && (actions || pipeline || others)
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

pub(crate) fn remark(app: &App, at: usize, remark: &Remark, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let review = remark.review.map(|it| match it {
        Reviewed::Approved => (texts.review_approved, theme.added),
        Reviewed::Refused => (texts.review_refused, theme.error),
        Reviewed::Needed => (texts.review_needed, theme.attention),
    });
    let small = |it: String| text(it).font(font::SMALL).color(theme.muted);
    let who = row()
        .key("who")
        .w_full()
        .gap(8.0)
        .center_y()
        .child(text(remark.author.clone()).key("author").font(font::SMALL_MEDIUM).color(theme.text))
        .children(review.map(|(said, color)| text(said).key("review").font(font::SMALL).color(color)))
        .children(remark.on.as_ref().map(|(path, line)| {
            let place = format!("{path}:{line}");
            text(place).key("on").font(font::CODE).color(theme.muted).truncate()
        }))
        .children(overview::span(remark.at, app.now).map(|it| small(it).key("at")));
    let body = (!remark.body.trim().is_empty()).then(|| written(&format!("remark-{at}"), &remark.body, look));
    col().key(format!("remark-{at}")).w_full().gap(4.0).child(who).children(body)
}

/// What somebody wrote there. Others may have written it, so only pages of the web open from it.
pub(crate) fn written(key: &str, said: &str, look: &Look) -> El {
    styled(key, said, look.theme.markdown().body_font(font::UI), look)
}

/// The same in this style.
pub(crate) fn styled(key: &str, said: &str, style: MarkdownStyle, look: &Look) -> El {
    let web = |url: &str| url.starts_with("https://") || url.starts_with("http://");
    Markdown::new(said)
        .key(format!("md-{key}"))
        .selectable(true)
        .scroll_wide(true)
        .style(style)
        .link_targets(web)
        .on_link_tx(move |_: &mut App, url, tx: &mut Tx| {
            if web(url) {
                drop(tx.open_url(url));
            }
        })
        .build(&look.theme.kit)
}
