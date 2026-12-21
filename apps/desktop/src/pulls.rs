//! The pull requests of a project, on its page: a list, and below the chosen one what it says and how it went.

use crucible_diff::Review;
use crucible_kit::{Look, button, chips, icon_button, working};
use crucible_proto::{
    Changes, CheckState, Discussing, Discussion, Failure, LineRemark, MergeAct, MergeState, Merging,
    ProjectId, Pull, PullDetail, PullEdit, PullFacet, PullOptions, PullState, Remark, Reviewed, ThreadId,
    ThreadState, Verdict,
};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, TextEdit, Tx, col, el, icon, row, spacer, text};
use rune_kit::{Checkbox, Markdown, Placement, Popover, SegmentedControl, TextArea, TextInput};

use crate::app::App;
use crate::overview;
use crate::project::{Listed, hint};
use crate::pull::signs;
use crate::reason;

/// What was asked for last, and the answer.
#[derive(Default)]
pub struct Pulls {
    of: Option<ProjectId>,
    /// Those that were merged or closed, instead of those that still wait.
    pub ended: bool,
    pub known: Option<Result<Vec<Pull>, Failure>>,
    asking: bool,
    /// The one that is unfolded.
    pub open: Option<u64>,
    pub detail: Option<(u64, Result<PullDetail, Failure>)>,
    /// The one shown on a page of its own, and what of it.
    pub viewing: Option<u64>,
    pub tab: PullTab,
    /// What it changes, and the user's comments on it.
    pub files: Review,
    files_asked: bool,
    pub files_failed: Option<Failure>,
    /// The review that is being written, beside the comments on the lines.
    pub verdict: Verdict,
    pub summary: TextEdit,
    pub sending: bool,
    pub sent: Option<Result<(), Failure>>,
    /// The log that is unfolded, by the address of its check. `None` while it is asked for.
    pub log: Option<(String, Option<Result<String, Failure>>)>,
    /// What the lines of the unfolded log are searched for, here and among the runs.
    pub log_find: TextEdit,
    /// Settled discussions are shown too.
    pub settled_too: bool,
    /// The discussion that is being answered, and the answer.
    pub answering: Option<(String, TextEdit)>,
    /// The discussion whose change is on its way.
    pub discussing: Option<String>,
    /// Why the last change of a discussion failed.
    pub discussed: Option<(String, Failure)>,
    /// Who and what pull requests of the project can be given, once asked.
    pub options: Option<Result<PullOptions, Failure>>,
    /// What of the pull request is being chosen.
    pub choosing: Option<PullFacet>,
    /// A change is on its way.
    pub editing: bool,
    pub edit_failed: Option<Failure>,
    /// The way of merging that is chosen, instead of the user's usual one.
    pub way: Option<Merging>,
    /// Its branch is kept after the merge.
    pub keep_branch: bool,
    /// The merge is asked for, and waits for the user to say yes.
    pub confirming: bool,
    /// What is done about the merge, while it is on its way.
    pub merging: Option<MergeAct>,
    pub merge_failed: Option<Failure>,
}

/// What the page of a pull request shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PullTab {
    #[default]
    Talk,
    Checks,
    Files,
}

const FILES: crucible_diff::Access<App> = crucible_diff::Access {
    read: |app| &app.pulls.files,
    write: |app| &mut app.pulls.files,
    choose: |_, _| {},
    ignore_space: |app, ignore| app.pulls.files.ignore_space(ignore),
    shared: |_| false,
    can_discard: |_| false,
    discard: |_, _, _| {},
    open_file: |_, _, _, _| {},
    send: App::pull_comments_to_agent,
    thread: false,
    file_history: None,
};

impl Pulls {
    /// How many wait in the project, once they are known.
    pub fn waiting(&self, project: ProjectId) -> Option<usize> {
        let known = self.known.as_ref()?.as_ref().ok()?;
        (self.of == Some(project) && !self.ended).then_some(known.len())
    }
}

impl App {
    /// Shows a pull request on a page of its own.
    pub fn view_pull(&mut self, number: u64) {
        if self.pulls.open != Some(number) {
            self.unfold_pull(number);
        }
        self.pulls.viewing = Some(number);
        self.pulls.tab = PullTab::Talk;
        (self.pulls.files, self.pulls.files_asked, self.pulls.files_failed) =
            (Review::default(), false, None);
        (self.pulls.verdict, self.pulls.summary, self.pulls.sent) =
            (Verdict::Comment, TextEdit::new(""), None);
        (self.pulls.answering, self.pulls.discussing, self.pulls.discussed) = (None, None, None);
        (self.pulls.way, self.pulls.keep_branch, self.pulls.confirming) = (None, false, false);
        (self.pulls.merging, self.pulls.merge_failed) = (None, None);
    }

    /// The project whose pull requests are known.
    pub fn pulls_project(&self) -> Option<ProjectId> {
        self.pulls.of
    }

    pub fn leave_pull(&mut self) {
        self.pulls.viewing = None;
    }

    pub fn show_pull_tab(&mut self, tab: PullTab) {
        self.pulls.tab = tab;
        if tab != PullTab::Files || self.pulls.files_asked {
            return;
        }
        if let (Some(number), Some(project), Some(link)) = (self.pulls.viewing, self.pulls.of, &self.link) {
            link.pull_diff(project, number);
            self.pulls.files_asked = true;
        }
    }

    pub fn pull_diff_known(&mut self, project: ProjectId, number: u64, found: Result<Changes, Failure>) {
        if self.pulls.of != Some(project) || self.pulls.viewing != Some(number) {
            return;
        }
        match found {
            Ok(changes) => {
                self.pulls.files.show(Some(changes));
                self.pulls.files_failed = None;
            }
            Err(failure) => self.pulls.files_failed = Some(failure),
        }
    }

    /// Whether what is written makes a review. Only a approval may say nothing.
    pub fn can_send_review(&self) -> bool {
        let said = !self.pulls.summary.text.trim().is_empty() || !self.pulls.files.comments().is_empty();
        !self.pulls.sending && (said || self.pulls.verdict == Verdict::Approve)
    }

    /// Sends the comments on the lines with the summary to GitHub, as of the commit that was looked at.
    pub fn send_review(&mut self) {
        let Some(number) = self.pulls.viewing.filter(|_| self.can_send_review()) else { return };
        let Some(pull) = self
            .pulls
            .known
            .as_ref()
            .and_then(|it| it.as_ref().ok())
            .and_then(|all| all.iter().find(|it| it.number == number))
        else {
            return;
        };
        let (Some(project), Some(link)) = (self.pulls.of, &self.link) else { return };
        let remarks = self.pulls.files.comments().into_iter().map(|it| LineRemark {
            path: it.path,
            removed: it.removed,
            from: it.from,
            to: it.to,
            text: it.text,
        });
        let body = self.pulls.summary.text.trim().to_owned();
        link.review_pull(project, number, pull.head.clone(), self.pulls.verdict, body, remarks.collect());
        (self.pulls.sending, self.pulls.sent) = (true, None);
    }

    pub fn reviewed(&mut self, project: ProjectId, number: u64, done: Result<(), Failure>) {
        if self.pulls.of != Some(project) || self.pulls.viewing != Some(number) {
            return;
        }
        self.pulls.sending = false;
        if done.is_ok() {
            self.pulls.files.set_comments(Vec::new());
            self.pulls.summary = TextEdit::new("");
            // What was said is there now.
            if let Some(link) = &self.link {
                link.pull_detail(project, number);
                link.pulls(project, self.pulls.ended);
            }
        }
        self.pulls.sent = Some(done);
    }

    /// Opens the field for an answer under a discussion.
    fn answer_discussion(&mut self, discussion: String, tx: &mut Tx) {
        let scope = format!("answer-{discussion}");
        self.pulls.answering = Some((discussion, TextEdit::new("")));
        tx.focus_when_shown_in(scope, "answer", false);
    }

    fn discussion_answer(&mut self) -> &mut TextEdit {
        &mut self.pulls.answering.get_or_insert_with(|| (String::new(), TextEdit::new(""))).1
    }

    /// Sends what is to be done with a discussion of the pull request on its page.
    pub fn discuss(&mut self, discussion: String, act: Discussing) {
        if self.pulls.discussing.is_some() {
            return;
        }
        let (Some(project), Some(number), Some(link)) = (self.pulls.of, self.pulls.viewing, &self.link)
        else {
            return;
        };
        link.discuss(project, number, discussion.clone(), act);
        (self.pulls.discussing, self.pulls.discussed) = (Some(discussion), None);
    }

    fn send_answer(&mut self) {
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
        if self.pulls.of != Some(project) || self.pulls.viewing != Some(number) {
            return;
        }
        self.pulls.discussing = None;
        match done {
            Ok(()) => {
                self.pulls.discussed = None;
                if self.pulls.answering.as_ref().is_some_and(|it| it.0 == discussion) {
                    self.pulls.answering = None;
                }
                // What changed is there now.
                if let Some(link) = &self.link {
                    link.pull_detail(project, number);
                }
            }
            Err(failure) => self.pulls.discussed = Some((discussion.to_owned(), failure)),
        }
    }

    /// Opens the choice of reviewers, assignees, labels or the milestone, or closes it.
    pub fn choose_facet(&mut self, facet: PullFacet) {
        if self.pulls.choosing == Some(facet) {
            self.pulls.choosing = None;
            return;
        }
        self.pulls.choosing = Some(facet);
        if self.pulls.options.as_ref().is_none_or(Result::is_err)
            && let (Some(project), Some(link)) = (self.pulls.of, &self.link)
        {
            self.pulls.options = None;
            link.pull_options(project);
        }
    }

    pub fn pull_options_known(&mut self, project: ProjectId, found: Result<PullOptions, Failure>) {
        if self.pulls.of == Some(project) {
            self.pulls.options = Some(found);
        }
    }

    /// Gives the pull request on its page the name, or takes it away.
    pub fn edit_pull(&mut self, facet: PullFacet, name: String, on: bool) {
        if self.pulls.editing {
            return;
        }
        let (Some(project), Some(number), Some(link)) = (self.pulls.of, self.pulls.viewing, &self.link)
        else {
            return;
        };
        link.edit_pull(project, number, PullEdit { facet, name, on });
        (self.pulls.editing, self.pulls.edit_failed) = (true, None);
        // One milestone only, so the choice is made.
        if facet == PullFacet::Milestone {
            self.pulls.choosing = None;
        }
    }

    pub fn pull_edited(&mut self, project: ProjectId, number: u64, done: Result<(), Failure>) {
        if self.pulls.of != Some(project) || self.pulls.viewing != Some(number) {
            return;
        }
        self.pulls.editing = false;
        match done {
            Ok(()) => {
                if let Some(link) = &self.link {
                    link.pull_detail(project, number);
                }
            }
            Err(failure) => self.pulls.edit_failed = Some(failure),
        }
    }

    /// Merges the pull request on its page, lets it be merged by itself, or brings its branch up to date.
    pub fn merge_on_page(&mut self, act: MergeAct) {
        if self.pulls.merging.is_some() {
            return;
        }
        let (Some(project), Some(number), Some(link)) = (self.pulls.of, self.pulls.viewing, &self.link)
        else {
            return;
        };
        let known = self.pulls.known.as_ref().and_then(|it| it.as_ref().ok());
        let Some(pull) = known.and_then(|it| it.iter().find(|it| it.number == number)) else { return };
        link.merge_on_page(project, number, pull.head.clone(), act);
        (self.pulls.merging, self.pulls.merge_failed, self.pulls.confirming) = (Some(act), None, false);
    }

    pub fn merged_on_page(
        &mut self,
        project: ProjectId,
        number: u64,
        act: MergeAct,
        done: Result<(), Failure>,
    ) {
        if self.pulls.of != Some(project) || self.pulls.viewing != Some(number) {
            return;
        }
        self.pulls.merging = None;
        if let Err(failure) = done {
            self.pulls.merge_failed = Some(failure);
            return;
        }
        // A merged one is not among those that wait any more, and its page stays until the user leaves it.
        if let MergeAct::Merge { .. } = act
            && let Some(Ok(known)) = &mut self.pulls.known
            && let Some(pull) = known.iter_mut().find(|it| it.number == number)
        {
            pull.state = PullState::Merged;
            if let Some(link) = &self.link {
                link.pull_detail(project, number);
            }
            return;
        }
        self.look_at_pulls();
    }

    fn summary(&mut self) -> &mut TextEdit {
        &mut self.pulls.summary
    }

    /// The comments on its changes go into the field of a new thread of the project. The user sends them.
    fn pull_comments_to_agent(&mut self, texts: &'static crucible_kit::Texts) {
        let comments = self.pulls.files.comments();
        let Some(number) = self.pulls.viewing.filter(|_| !comments.is_empty()) else { return };
        let asked = texts.pull_comments_for_agent.replacen("{}", &number.to_string(), 1);
        let written = format!("{asked}\n\n{}", crucible_diff::message(&comments, texts));
        self.pulls.files.set_comments(Vec::new());
        let project = self.pulls.of;
        self.pulls.viewing = None;
        self.new_thread(project);
        *self.draft_mut() = TextEdit::new(&written);
    }

    /// Shows the list of a project, wherever the window was.
    pub fn show_pulls(&mut self) {
        self.new_thread(self.place());
        self.list_on_page(Listed::Pulls);
    }

    pub fn list_on_page(&mut self, listed: Listed) {
        self.listed = listed;
        self.look_at_pulls();
        self.look_at_history();
        self.look_at_names();
        self.look_at_releases();
        self.look_at_runs();
        self.look_at_issues();
    }

    /// Those that wait in the project in sight, once they are known.
    pub fn waiting_pulls(&self) -> &[Pull] {
        let known = self.pulls.known.as_ref().and_then(|it| it.as_ref().ok());
        let here = self.pulls.of.is_some() && self.pulls.of == self.project() && !self.pulls.ended;
        known.filter(|_| here).map_or(&[], Vec::as_slice)
    }

    /// For the palette: asks for those that wait in the project in sight, unless they are known or asked for.
    pub fn look_at_waiting_pulls(&mut self) {
        let Some(project) = self.project() else { return };
        let known = self.pulls.of == Some(project) && !self.pulls.ended && self.pulls.known.is_some();
        if known || self.pulls.asking {
            return;
        }
        if let Some(link) = &self.link {
            self.pulls = Pulls { of: Some(project), ..Pulls::default() };
            self.pulls.asking = true;
            link.pulls(project, false);
        }
    }

    /// Asks for the list if it is in sight. What is known of another project is gone then.
    pub fn look_at_pulls(&mut self) {
        let project = self.project();
        if self.listed != Listed::Pulls || self.open.is_some() {
            return;
        }
        if self.pulls.of != project {
            self.pulls = Pulls { of: project, ended: self.pulls.ended, ..Pulls::default() };
        }
        if let (Some(project), Some(link)) = (project, &self.link)
            && !self.pulls.asking
        {
            self.pulls.asking = true;
            link.pulls(project, self.pulls.ended);
            if let Some(number) = self.pulls.open {
                link.pull_detail(project, number);
            }
        }
    }

    pub fn pulls_known(&mut self, project: ProjectId, ended: bool, result: Result<Vec<Pull>, Failure>) {
        if self.pulls.of != Some(project) {
            return;
        }
        self.pulls.asking = false;
        if self.pulls.ended == ended {
            self.pulls.known = Some(result);
        } else {
            // The other ones were asked for meanwhile.
            self.look_at_pulls();
        }
    }

    pub fn pull_detail_known(
        &mut self,
        project: ProjectId,
        number: u64,
        result: Result<PullDetail, Failure>,
    ) {
        if self.pulls.of == Some(project) && self.pulls.open == Some(number) {
            self.pulls.detail = Some((number, result));
        }
    }

    /// Shows the log of a check, or folds it again.
    fn toggle_log(&mut self, url: String) {
        if self.pulls.log.as_ref().is_some_and(|it| it.0 == url) {
            self.pulls.log = None;
            return;
        }
        if let (Some(project), Some(link)) = (self.pulls.of, &self.link) {
            link.check_log(project, url.clone());
            self.pulls.log = Some((url, None));
            self.pulls.log_find = TextEdit::new("");
        }
    }

    pub(crate) fn log_find(&mut self) -> &mut TextEdit {
        &mut self.pulls.log_find
    }

    pub fn log_known(&mut self, url: &str, log: Result<String, Failure>) {
        if let Some(it) = self.pulls.log.as_mut().filter(|it| it.0 == url) {
            it.1 = Some(log);
        }
    }

    /// Puts for a new thread of the project what failed into its field, for an agent to find out why. The user sends it.
    pub(crate) fn hand_over(&mut self, written: &str, tx: &mut Tx) {
        let project = self.project().or(self.pulls.of);
        self.pulls.viewing = None;
        self.new_thread(project);
        *self.draft_mut() = TextEdit::new(written);
        tx.focus_when_shown_in("composer", "input", false);
    }

    fn turn_pulls(&mut self, ended: bool) {
        if self.pulls.ended != ended {
            self.pulls.ended = ended;
            (self.pulls.known, self.pulls.open, self.pulls.detail) = (None, None, None);
            self.look_at_pulls();
        }
    }

    pub fn unfold_pull(&mut self, number: u64) {
        self.pulls.detail = None;
        self.pulls.open = (self.pulls.open != Some(number)).then_some(number);
        if let (Some(number), Some(project), Some(link)) = (self.pulls.open, self.pulls.of, &self.link) {
            link.pull_detail(project, number);
        }
    }

    /// The thread that works on the branch of a pull request, rather one that is not put away.
    fn thread_on(&self, branch: &str) -> Option<ThreadId> {
        let project = self.pulls.of?;
        let on = |it: &&crucible_proto::Thread| {
            it.project == Some(project) && it.branch.as_deref() == Some(branch)
        };
        let found = self.state.threads.values().filter(on);
        found.max_by_key(|it| (it.state == ThreadState::Active, it.updated)).map(|it| it.id)
    }
}

pub fn list(app: &App, look: &Look) -> El {
    let texts = look.texts;
    let pulls = &app.pulls;
    let shown = pulls.known.as_ref().and_then(|it| it.as_ref().ok()).map(Vec::len);
    let counted = |ended: bool| shown.filter(|_| pulls.ended == ended);
    let options = [(texts.pulls_open, counted(false)), (texts.pulls_ended, counted(true))];
    let state = chips(look, texts.pull_requests, &options, pulls.ended as usize, |at| {
        move |app: &mut App| app.turn_pulls(at == 1)
    })
    .key("state");
    let again =
        icon_button(look, &icons::REFRESH, texts.look_again).key("again").on_press(App::look_at_pulls);
    let controls = row()
        .key("controls")
        .w_full()
        .px(10.0)
        .py(4.0)
        .gap(8.0)
        .center_y()
        .child(state)
        .child(spacer())
        .children(pulls.asking.then(|| working(look, look.theme.muted)))
        .child(again);
    let rows = match &pulls.known {
        None => Vec::new(),
        Some(Err(failure)) => vec![hint(&reason::said(failure, texts), look)],
        Some(Ok(all)) if all.is_empty() => {
            vec![hint(if pulls.ended { texts.no_ended_pulls } else { texts.no_open_pulls }, look)]
        }
        Some(Ok(all)) => all.iter().map(|it| entry(app, it, look)).collect(),
    };
    col().key("pulls").w_full().gap(1.0).child(controls).children(rows)
}

fn entry(app: &App, pull: &Pull, look: &Look) -> El {
    let number = pull.number;
    let open = app.pulls.open == Some(number);
    let line = line(app, pull, open, look).on_press(move |app: &mut App| app.unfold_pull(number));
    col().key(format!("pull-{number}")).w_full().child(line).children(open.then(|| detail(app, pull, look)))
}

fn line(app: &App, pull: &Pull, open: bool, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let (glyph, color, mark, label) = signs(pull, look);
    let small = |it: String| text(it).font(font::SMALL).color(theme.muted);
    let mut about = vec![format!("#{}", pull.number)];
    about.extend((!pull.author.is_empty()).then(|| pull.author.clone()));
    about.extend((!pull.branch.is_empty()).then(|| format!("{} → {}", pull.branch, pull.base)));
    let review = match pull.review {
        Some(Reviewed::Approved) => Some((texts.review_approved, theme.added)),
        Some(Reviewed::Refused) => Some((texts.review_refused, theme.error)),
        Some(Reviewed::Needed) => Some((texts.review_needed, theme.attention)),
        None => None,
    };
    let unmerged = matches!(pull.state, PullState::Open | PullState::Draft);
    let conflicts = (pull.conflicts && unmerged)
        .then(|| (texts.pull_conflicts.replacen("{}", &pull.base, 1), theme.error));
    let review = review.filter(|_| unmerged).map(|(said, color)| (said.to_owned(), color));
    let notes = conflicts
        .into_iter()
        .chain(review)
        .enumerate()
        .map(|(at, (said, color))| text(said).key(format!("note-{at}")).font(font::SMALL).color(color));
    let words = col()
        .key("words")
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
        .child(text(pull.title.clone()).key("title").font(font::UI).color(theme.text).truncate())
        .child(small(about.join(" · ")).key("about").truncate());
    row()
        .key("line")
        .w_full()
        .px(10.0)
        .py(7.0)
        .gap(10.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover(theme.raised)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{label}: {}", pull.title))
        .expanded(open)
        .focusable(true)
        .child(icon(glyph, size::ICON).color(color).a11y_hidden())
        .child(words)
        .children(notes)
        .children(mark.map(|it| it.key("checks").a11y_hidden()))
        .children(overview::span(pull.updated, app.now).map(|it| small(it).key("updated")))
}

fn detail(app: &App, pull: &Pull, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let url = pull.url.clone();
    let browse = button(look, texts.in_browser, false, true, move |_: &mut App, tx: &mut Tx| {
        drop(tx.open_url(&url));
    });
    let thread = app.thread_on(&pull.branch).map(|id| {
        button(look, texts.go_to_thread, true, true, move |app: &mut App| app.go_to(id)).key("thread")
    });
    let size = [(pull.added, "+", theme.added), (pull.removed, "−", theme.removed)]
        .map(|(n, sign, color)| text(format!("{sign}{n}")).key(sign).font(font::SMALL_MEDIUM).color(color));
    let actions = row()
        .key("actions")
        .w_full()
        .gap(8.0)
        .center_y()
        .flex_wrap()
        .children(size)
        .child(spacer())
        .child({
            let number = pull.number;
            button(look, texts.pull_page, false, true, move |app: &mut App| app.view_pull(number)).key("page")
        })
        .child(browse.key("browse"))
        .children(thread);
    let parts = match app.pulls.detail.as_ref().filter(|it| it.0 == pull.number).map(|it| &it.1) {
        None => vec![row().key("waiting").child(working(look, theme.muted))],
        Some(Err(failure)) => vec![hint(&reason::said(failure, texts), look).px(0.0)],
        Some(Ok(detail)) => told(app, detail, look),
    };
    col()
        .key("detail")
        .w_full()
        .ml(size::ICON + 20.0)
        .pr(size::ICON + 30.0)
        .pt(4.0)
        .pb(16.0)
        .gap(12.0)
        .child(actions)
        .children(parts)
}

fn told(app: &App, detail: &PullDetail, look: &Look) -> Vec<El> {
    let mut parts = vec![body(detail, look)];
    parts.extend(checks(app, detail, look));
    parts.extend(remarks(app, detail, look));
    parts
}

fn body(detail: &PullDetail, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let body = match detail.body.trim() {
        "" => text(texts.no_description).font(font::UI).color(theme.muted),
        body => written("body", body, look),
    };
    body.key("body")
}

fn checks(app: &App, detail: &PullDetail, look: &Look) -> Option<El> {
    let (theme, texts) = (&look.theme, look.texts);
    {
        if detail.checks.is_empty() {
            return None;
        }
        let checks = detail.checks.iter().enumerate().map(|(at, it)| {
            let (mark, said) = match it.state {
                CheckState::Passed => (icon(&icons::CHECK, 14.0).color(theme.added), texts.check_passed),
                CheckState::Failed => (icon(&icons::X, 14.0).color(theme.error), texts.check_failed),
                CheckState::Pending => {
                    (icon(&icons::CIRCLE, 10.0).color(theme.attention), texts.check_pending)
                }
            };
            let line = row()
                .key(format!("check-{at}"))
                .w_full()
                .min_h(size::TARGET)
                .gap(8.0)
                .center_y()
                .radius(size::CONTROL_RADIUS)
                .child(row().size(size::ICON, size::ICON).center().child(mark.a11y_hidden()))
                .child(text(it.name.clone()).font(font::UI).color(theme.text).truncate().shrink());
            let actions =
                (it.url.as_deref().is_some_and(is_job) && it.state == CheckState::Failed).then(|| {
                    let url = it.url.clone().unwrap_or_default();
                    let open = app.pulls.log.as_ref().is_some_and(|it| it.0 == url);
                    let name = if open { texts.hide_log } else { texts.show_log };
                    button(look, name, false, true, move |app: &mut App| app.toggle_log(url.clone()))
                        .key("log")
                });
            let line = match it.url.clone() {
                Some(url) => line
                    .role("link")
                    .label(format!("{}: {said}", it.name))
                    .help(texts.pull_open_in_browser)
                    .hover(theme.raised)
                    .cursor(Cursor::Pointer)
                    .focusable(true)
                    .on_press(move |_: &mut App, tx: &mut Tx| drop(tx.open_url(&url))),
                None => line.label(format!("{}: {said}", it.name)),
            };
            let line = row()
                .key(format!("check-{at}"))
                .w_full()
                .gap(8.0)
                .center_y()
                .child(line.key("line").w(0.0).grow(1.0));
            let shown = app.pulls.log.as_ref().filter(|log| Some(&log.0) == it.url.as_ref());
            let asked = texts.fix_check.replacen("{}", &it.name, 1).replacen(
                "{}",
                &detail_number(app).to_string(),
                1,
            );
            let log = shown.map(|(_, log)| log_view(app, log.as_ref(), asked, look));
            col().key(format!("check-{at}")).w_full().gap(6.0).child(line.children(actions)).children(log)
        });
        Some(part("checks", texts.checks, checks.collect(), look))
    }
}

fn remarks(app: &App, detail: &PullDetail, look: &Look) -> Option<El> {
    if detail.remarks.is_empty() {
        return None;
    }
    let remarks = detail.remarks.iter().enumerate();
    let remarks = remarks.map(|(at, it)| remark(app, at, it, look)).collect();
    Some(part("remarks", look.texts.remarks, remarks, look).gap(12.0))
}

/// A pull request on a page of its own: what was said, its checks and what it changes.
/// A `low` window gets a smaller title.
pub fn page(app: &App, look: &Look, low: bool, layer: &mut Vec<El>) -> Option<El> {
    let number = app.pulls.viewing.filter(|_| app.open.is_none() && app.listed == Listed::Pulls)?;
    let pull = app.pulls.known.as_ref()?.as_ref().ok()?.iter().find(|it| it.number == number)?;
    let (theme, texts) = (&look.theme, look.texts);
    let back = row()
        .key("back")
        .h(size::ROW)
        .px(8.0)
        .gap(6.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover_fill(theme.raised)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{}: {}", texts.back, texts.pull_requests))
        .focusable(true)
        .child(icon(&icons::ARROW_LEFT, 14.0).color(theme.muted).a11y_hidden())
        .child(text(texts.pull_requests).font(font::UI).color(theme.muted))
        .on_press(App::leave_pull);
    let big = if low { font::TITLE } else { font::QUESTION };
    let title = row()
        .key("title")
        .w_full()
        .gap(10.0)
        .child(text(pull.title.clone()).key("name").font(big).color(theme.text).shrink())
        .child(text(format!("#{number}")).key("number").font(big).color(theme.muted));
    let (glyph, color, _, _) = signs(pull, look);
    let label = match pull.state {
        PullState::Open => texts.pull_open,
        PullState::Draft => texts.pull_draft,
        PullState::Merged => texts.pull_merged,
        PullState::Closed => texts.pull_closed,
    };
    let author = (!pull.author.is_empty())
        .then(|| text(pull.author.clone()).key("author").font(font::SMALL).color(theme.muted));
    // Where it goes, from where, each to be copied.
    let branches = (!pull.branch.is_empty()).then(|| {
        row()
            .key("branches")
            .gap(4.0)
            .center_y()
            .min_w(0.0)
            .shrink()
            .child(branch_chip("base", &pull.base, look))
            .child(icon(&icons::ARROW_LEFT, 12.0).color(theme.muted).a11y_hidden())
            .child(branch_chip("head", &pull.branch, look))
    });
    let state = row()
        .key("state")
        .h(26.0)
        .px(8.0)
        .gap(6.0)
        .center_y()
        .radius(13.0)
        .fill(theme.raised)
        .child(icon(glyph, 14.0).color(color).a11y_hidden())
        .child(text(label).font(font::SMALL_MEDIUM).color(color));
    let size = [(pull.added, "+", theme.added), (pull.removed, "−", theme.removed)]
        .map(|(n, sign, color)| text(format!("{sign}{n}")).key(sign).font(font::SMALL_MEDIUM).color(color));
    let stat = row().key("diffstat").gap(6.0).center_y().children(size).child(diffstat_bar(pull, look));
    let url = pull.url.clone();
    let browse = button(look, texts.in_browser, false, true, move |_: &mut App, tx: &mut Tx| {
        drop(tx.open_url(&url));
    })
    .key("browse");
    let thread = app.thread_on(&pull.branch).map(|id| {
        button(look, texts.go_to_thread, true, true, move |app: &mut App| app.go_to(id)).key("thread")
    });
    // On the right, and when there is no room, together below.
    let actions = row()
        .key("actions")
        .gap(10.0)
        .center_y()
        .grow(1.0)
        .justify_end()
        .flex_wrap()
        .children(checks_summary(pull, look))
        .child(browse)
        .children(thread);
    let meta = row()
        .key("meta")
        .w_full()
        .gap(10.0)
        .center_y()
        .flex_wrap()
        .child(state)
        .children(author)
        .children(branches)
        .child(stat)
        .child(actions);
    let detail = app.pulls.detail.as_ref().filter(|it| it.0 == number).map(|it| &it.1);
    let known = detail.and_then(|it| it.as_ref().ok());
    let counted = |n: usize| (n > 0).then(|| n.to_string());
    let files = app.pulls.files.files().len();
    let tabs = [
        (
            PullTab::Talk,
            texts.conversation,
            "talk",
            known.and_then(|it| counted(said(it).len() + it.discussions.len())),
        ),
        (PullTab::Checks, texts.checks, "checks", known.and_then(|it| counted(it.checks.len()))),
        (PullTab::Files, texts.pull_files, "files", counted(files)),
    ]
    .map(|(tab, name, key, count)| {
        let shown = app.pulls.tab == tab;
        let color = if shown { theme.text } else { theme.muted };
        let face = row()
            .key(format!("{key}-tab"))
            .h(size::ROW)
            .px(10.0)
            .gap(6.0)
            .center_y()
            .radius(size::CONTROL_RADIUS)
            .cursor(Cursor::Pointer)
            .role("tab")
            .label(name.to_owned())
            .a11y_selected(shown)
            .focusable(true)
            .child(text(name.to_owned()).font(font::UI_MEDIUM).color(color))
            .children(count.map(|it| text(it).key("count").font(font::SMALL).color(theme.muted)))
            .on_press(move |app: &mut App| app.show_pull_tab(tab));
        if shown { crucible_kit::raised(look, face) } else { face.hover_fill(theme.raised) }
    });
    let tabs = row().key("tabs").w_full().gap(2.0).role("tablist").children(tabs);
    let head = col()
        .key("head")
        .w_full()
        .gap(10.0)
        .px(24.0)
        .pt(12.0)
        .pb(8.0)
        .child(back)
        .child(title)
        .child(meta)
        .child(tabs);
    let waiting = || row().key("waiting").px(24.0).py(24.0).child(working(look, theme.muted));
    let body = match (app.pulls.tab, detail) {
        (PullTab::Files, _) => match (&app.pulls.files_failed, app.pulls.files.totals()) {
            (Some(failure), _) => {
                col().key("failed").px(24.0).child(hint(&reason::said(failure, texts), look).px(0.0))
            }
            (None, None) => waiting(),
            (None, Some(_)) => {
                let changes = crucible_diff::review(app, look, FILES, layer).grow(1.0).min_h(0.0);
                col().key("files").w_full().grow(1.0).min_h(0.0).child(changes).child(reviewing(app, look))
            }
        },
        (_, None) => waiting(),
        (_, Some(Err(failure))) => {
            col().key("failed").px(24.0).child(hint(&reason::said(failure, texts), look).px(0.0))
        }
        (tab, Some(Ok(detail))) => {
            let parts: Vec<El> = match tab {
                PullTab::Checks => checks(app, detail, look).into_iter().collect(),
                _ => talk(app, detail, look, layer),
            };
            let parts =
                col().key("parts").w_full().max_w(look.chat).px(24.0).py(12.0).gap(16.0).children(parts);
            let parts = row().key("middle").w_full().justify_center().child(parts);
            col().key("scroll").w_full().grow(1.0).min_h(0.0).scroll(rune::ScrollSpec::default()).child(parts)
        }
    };
    let body = body.key("body");
    Some(
        col()
            .key("pull-page")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .child(head)
            .child(row().key("rule").w_full().h(1.0).fill(theme.line))
            .child(body),
    )
}

/// What is said of the pull request as a whole. Remarks on lines are in their discussions, where those are known.
fn said(detail: &PullDetail) -> Vec<&Remark> {
    let known = !detail.discussions.is_empty();
    detail.remarks.iter().filter(|it| !known || it.on.is_none()).collect()
}

/// The page's talk: the description, what is said of the whole, and the discussions on lines.
fn talk(app: &App, detail: &PullDetail, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let mut parts = vec![facets(app, detail, look, layer), body(detail, look)];
    let said = said(detail);
    if !said.is_empty() {
        let rows = said.into_iter().enumerate().map(|(at, it)| remark(app, at, it, look)).collect();
        parts.push(part("remarks", look.texts.remarks, rows, look).gap(12.0));
    }
    parts.extend(discussions(app, detail, look));
    parts.extend(merge_box(app, detail, look));
    parts
}

/// What stands between the pull request and its merge, and the merge itself.
fn merge_box(app: &App, detail: &PullDetail, look: &Look) -> Option<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let number = app.pulls.viewing?;
    let pull = app.pulls.known.as_ref()?.as_ref().ok()?.iter().find(|it| it.number == number)?;
    let merge = detail.merge.as_ref().filter(|_| matches!(pull.state, PullState::Open | PullState::Draft))?;
    let busy = app.pulls.merging.is_some();
    let way = app.pulls.way.filter(|it| merge.ways.contains(it)).or(merge.ways.first().copied())?;
    let (said, color) = match merge.state {
        MergeState::Clean => (texts.merge_clean.to_owned(), theme.added),
        MergeState::Unstable => (texts.merge_unstable.to_owned(), theme.attention),
        MergeState::Blocked => (texts.merge_blocked.to_owned(), theme.error),
        MergeState::Behind => (texts.merge_behind.replacen("{}", &pull.base, 1), theme.attention),
        MergeState::Conflicts => (texts.pull_conflicts.replacen("{}", &pull.base, 1), theme.error),
        MergeState::Draft => (texts.merge_draft.to_owned(), theme.muted),
        MergeState::Unknown => (texts.merge_unknown.to_owned(), theme.muted),
    };
    let name = |it: Merging| match it {
        Merging::Squash => texts.merge_squash,
        Merging::Merge => texts.merge_commit,
        Merging::Rebase => texts.merge_rebase,
    };
    let mut notes = vec![text(said).key("state").font(font::UI).color(color).wrap()];
    if merge.queued {
        notes.push(text(texts.merge_queued).key("queued").font(font::SMALL).color(theme.muted).wrap());
    }
    if let Some(auto) = merge.auto {
        let said = texts.merge_auto_on.replacen("{}", name(auto), 1);
        notes.push(text(said).key("auto").font(font::SMALL).color(theme.muted).wrap());
    }
    if let Some(failure) = &app.pulls.merge_failed {
        let said = reason::said(failure, texts);
        notes.push(text(said).key("failed").font(font::SMALL).color(theme.error).wrap());
    }
    let can_merge = matches!(merge.state, MergeState::Clean | MergeState::Unstable) && merge.auto.is_none();
    let mut actions: Vec<El> = Vec::new();
    if merge.auto.is_some() {
        actions.push(
            button(look, texts.merge_auto_off, false, !busy, |app: &mut App| {
                app.merge_on_page(MergeAct::StopAuto);
            })
            .key("stop-auto"),
        );
    }
    if merge.state == MergeState::Behind && merge.can_update {
        actions.push(
            button(look, texts.update_branch, false, !busy, |app: &mut App| {
                app.merge_on_page(MergeAct::Update)
            })
            .key("update"),
        );
    }
    if merge.auto.is_none() && merge.can_auto && !can_merge && merge.state != MergeState::Conflicts {
        actions.push(
            button(look, texts.merge_auto, false, !busy, move |app: &mut App| {
                app.merge_on_page(MergeAct::Auto(way));
            })
            .key("auto"),
        );
    }
    let mut parts = notes;
    if can_merge {
        if merge.ways.len() > 1 {
            let names: Vec<&str> = merge.ways.iter().map(|it| name(*it)).collect();
            let ways = merge.ways.clone();
            let chosen = ways.iter().position(|it| *it == way);
            let how = SegmentedControl::new(&names, chosen)
                .key("how")
                .label(texts.merge)
                .fit()
                .look(theme.segmented())
                .on_pick(move |app: &mut App, at, _| app.pulls.way = ways.get(at).copied())
                .build(&theme.kit);
            parts.push(row().key("ways").child(how));
        }
        let delete = !merge.foreign && !merge.deletes_branch;
        if delete {
            let keep = app.pulls.keep_branch;
            let said = text(texts.delete_branch_after).font(font::SMALL_MEDIUM).color(theme.text);
            parts.push(
                Checkbox::new(!keep)
                    .label(texts.delete_branch_after)
                    .label_with(|_, _| said)
                    .gap(7.0)
                    .on_toggle(|app: &mut App| app.pulls.keep_branch = !app.pulls.keep_branch)
                    .build(&theme.kit)
                    .key("delete-branch")
                    .min_h(size::TARGET)
                    .center_y(),
            );
        }
        let act = MergeAct::Merge { how: way, delete: delete && !app.pulls.keep_branch };
        if app.pulls.confirming {
            let question =
                texts.merge_into.replacen("{}", &format!("#{number}"), 1).replacen("{}", &pull.base, 1);
            parts.push(text(question).key("question").font(font::UI).color(theme.text).wrap());
            actions.push(
                button(look, texts.cancel, false, !busy, |app: &mut App| app.pulls.confirming = false)
                    .key("cancel"),
            );
            actions.push(
                button(look, texts.merge, true, !busy, move |app: &mut App| app.merge_on_page(act))
                    .key("merge"),
            );
        } else {
            actions.push(
                button(look, texts.merge, true, !busy, |app: &mut App| app.pulls.confirming = true)
                    .key("merge"),
            );
        }
    }
    if busy {
        actions.insert(0, working(look, theme.muted));
    }
    if !actions.is_empty() {
        parts.push(
            row()
                .key("merge-actions")
                .w_full()
                .gap(8.0)
                .center_y()
                .justify_end()
                .flex_wrap()
                .children(actions),
        );
    }
    let rows = vec![col().key("rows").w_full().gap(10.0).children(parts)];
    Some(part("merge", texts.merge, rows, look))
}

/// Who reviews it and is assigned, its labels and its milestone, each to be changed.
fn facets(app: &App, detail: &PullDetail, look: &Look, layer: &mut Vec<El>) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let all = [
        (PullFacet::Reviewers, texts.facet_reviewers, "reviewers", detail.reviewers.clone()),
        (PullFacet::Assignees, texts.facet_assignees, "assignees", detail.assignees.clone()),
        (PullFacet::Labels, texts.facet_labels, "labels", detail.labels.clone()),
        (
            PullFacet::Milestone,
            texts.facet_milestone,
            "milestone",
            detail.milestone.clone().into_iter().collect(),
        ),
    ];
    let rows: Vec<El> = all
        .into_iter()
        .map(|(facet, name, key, chosen)| {
            let label = text(name).key("name").font(font::SMALL).color(theme.muted).w(110.0);
            let chips = chosen.iter().map(|it| {
                let gone = it.clone();
                let remove = icon_button(look, &icons::X, &texts.facet_remove.replacen("{}", it, 1))
                    .key("remove")
                    .on_press(move |app: &mut App| app.edit_pull(facet, gone.clone(), false));
                row()
                    .key(format!("chip-{it}"))
                    .h(28.0)
                    .pl(8.0)
                    .gap(2.0)
                    .center_y()
                    .radius(14.0)
                    .fill(theme.raised)
                    .child(text(it.clone()).font(font::SMALL).color(theme.text).truncate().shrink())
                    .child(remove.size(size::TARGET, size::TARGET))
            });
            let none = chosen
                .is_empty()
                .then(|| text(texts.facet_none).key("none").font(font::SMALL).color(theme.muted));
            let change = texts.facet_change.replacen("{}", name, 1);
            let trigger = icon_button(look, &icons::PLUS, &change)
                .key("change")
                .on_press(move |app: &mut App| app.choose_facet(facet));
            let open = app.pulls.choosing == Some(facet);
            let mut popover = Popover::new(format!("choose-{key}"))
                .trigger(trigger)
                .label(&change)
                .open(open)
                .on_close(|app: &mut App| app.pulls.choosing = None)
                .close_on_escape(true)
                .placement(Placement::BottomStart)
                .width(260.0);
            if open {
                popover = popover.child(choices(app, facet, &chosen, look));
            }
            row()
                .key(key)
                .w_full()
                .min_h(size::TARGET)
                .gap(6.0)
                .center_y()
                .flex_wrap()
                .child(label)
                .children(none)
                .children(chips)
                .child(popover.build(&theme.kit, layer))
        })
        .collect();
    let failed = app.pulls.edit_failed.as_ref().map(|failure| {
        text(reason::said(failure, texts)).key("failed").font(font::SMALL).color(theme.error).wrap()
    });
    col()
        .key("facets")
        .w_full()
        .gap(2.0)
        .children(rows)
        .children(app.pulls.editing.then(|| row().key("editing").child(working(look, theme.muted))))
        .children(failed)
}

/// What can be chosen, those chosen marked. A press gives it or takes it away.
fn choices(app: &App, facet: PullFacet, chosen: &[String], look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let options = match &app.pulls.options {
        None => return col().key("choices").px(12.0).py(12.0).child(working(look, theme.muted)),
        Some(Err(failure)) => {
            return col()
                .key("choices")
                .px(12.0)
                .py(12.0)
                .child(text(reason::said(failure, texts)).font(font::SMALL).color(theme.error).wrap());
        }
        Some(Ok(options)) => options,
    };
    let names = match facet {
        PullFacet::Reviewers | PullFacet::Assignees => &options.people,
        PullFacet::Labels => &options.labels,
        PullFacet::Milestone => &options.milestones,
    };
    // Those chosen that the options do not hold, such as a team, can still be taken away.
    let mut all: Vec<&String> = chosen.iter().filter(|it| !names.contains(it)).collect();
    all.extend(names);
    if all.is_empty() {
        return col()
            .key("choices")
            .px(12.0)
            .py(12.0)
            .child(text(texts.facet_nothing).font(font::SMALL).color(theme.muted));
    }
    let rows = all.into_iter().enumerate().map(|(at, name)| {
        let on = chosen.contains(name);
        let given = name.clone();
        let mark =
            row().size(16.0, 16.0).center().children(on.then(|| icon(&icons::CHECK, 14.0).color(theme.text)));
        row()
            .key(format!("choice-{at}"))
            .w_full()
            .h(size::ROW)
            .px(8.0)
            .gap(8.0)
            .center_y()
            .radius(size::CONTROL_RADIUS)
            .hover_fill(theme.raised)
            .cursor(Cursor::Pointer)
            .role("option")
            .a11y_selected(on)
            .label(name.clone())
            .focusable(true)
            .child(mark.a11y_hidden())
            .child(text(name.clone()).font(font::UI).color(theme.text).truncate().shrink())
            .on_press(move |app: &mut App| app.edit_pull(facet, given.clone(), !on))
    });
    col()
        .key("choices")
        .w_full()
        .px(4.0)
        .py(4.0)
        .max_h(280.0)
        .scroll(rune::ScrollSpec::default())
        .children(rows.collect::<Vec<_>>())
}

fn discussions(app: &App, detail: &PullDetail, look: &Look) -> Option<El> {
    if detail.discussions.is_empty() {
        return None;
    }
    let (theme, texts) = (&look.theme, look.texts);
    let names = [texts.discussions_open, texts.discussions_all];
    let chosen = usize::from(app.pulls.settled_too);
    let shown = SegmentedControl::new(&names, Some(chosen))
        .key("shown")
        .label(texts.discussions_shown)
        .width(None)
        .look(theme.segmented())
        .on_pick(|app: &mut App, at, _| app.pulls.settled_too = at == 1)
        .build(&theme.kit);
    let name = text(texts.discussions).key("name").font(font::UI_MEDIUM).color(theme.text);
    let head = row()
        .key("head")
        .w_full()
        .gap(8.0)
        .center_y()
        .child(name)
        .child(spacer())
        .child(row().key("shown-box").w(180.0).child(shown));
    let shown: Vec<_> = detail.discussions.iter().filter(|it| app.pulls.settled_too || !it.settled).collect();
    let rows: Vec<El> = if shown.is_empty() {
        vec![text(texts.discussions_all_settled).key("none").font(font::SMALL).color(theme.muted)]
    } else {
        shown.into_iter().map(|it| discussion(app, it, look)).collect()
    };
    Some(col().key("discussions").w_full().gap(12.0).child(head).children(rows))
}

fn discussion(app: &App, discussion: &Discussion, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let id = discussion.id.clone();
    let small = |it: &str, color| text(it.to_owned()).font(font::SMALL).color(color);
    let place = format!("{}:{}", discussion.path, discussion.line);
    let place = text(place).key("place").font(font::CODE).color(theme.muted).truncate().shrink();
    let head = row()
        .key("head")
        .w_full()
        .gap(8.0)
        .center_y()
        .child(place)
        .children(
            discussion.outdated.then(|| small(texts.discussion_outdated, theme.attention).key("outdated")),
        )
        .children(discussion.settled.then(|| small(texts.discussion_settled, theme.added).key("settled")));
    let said = discussion.remarks.iter().enumerate().map(|(at, it)| {
        let mut it = it.clone();
        it.on = None;
        remark(app, at, &it, look)
    });
    let busy = app.pulls.discussing.as_ref() == Some(&discussion.id);
    let answering = app.pulls.answering.as_ref().filter(|it| it.0 == discussion.id);
    let answer = answering.map(|(_, said)| {
        let field = TextArea::new(said)
            .plain()
            .label(texts.discussion_answer_field)
            .placeholder(texts.discussion_answer_field)
            .width(None)
            .auto_grow(1, 6)
            .on_edit(App::discussion_answer)
            .build(&theme.kit)
            .key("answer");
        let field = row()
            .key(format!("answer-{}", discussion.id))
            .w_full()
            .px(8.0)
            .py(4.0)
            .radius(size::CONTROL_RADIUS)
            .border(1.0, theme.line)
            .child(field.grow(1.0));
        let can = !busy && !said.text.trim().is_empty();
        let cancel = button(look, texts.cancel, false, true, |app: &mut App| app.pulls.answering = None);
        let send = button(look, texts.send, true, can, App::send_answer);
        let line = row()
            .key("answer-line")
            .w_full()
            .gap(8.0)
            .child(spacer())
            .child(cancel.key("cancel"))
            .child(send.key("send"));
        col().key("answering").w_full().gap(6.0).child(field).child(line)
    });
    let settle = if discussion.settled {
        (texts.discussion_reopen, Discussing::Reopen)
    } else {
        (texts.discussion_settle, Discussing::Settle)
    };
    let to_answer = (answering.is_none()).then(|| {
        let id = id.clone();
        button(look, texts.discussion_answer, false, !busy, move |app: &mut App, tx: &mut Tx| {
            app.answer_discussion(id.clone(), tx)
        })
        .key("to-answer")
    });
    let (name, act) = settle;
    let settle = button(look, name, false, !busy, move |app: &mut App| app.discuss(id.clone(), act.clone()))
        .key("settle");
    let acts = row()
        .key("acts")
        .w_full()
        .gap(8.0)
        .center_y()
        .child(spacer())
        .children(busy.then(|| working(look, theme.muted)))
        .children(to_answer)
        .child(settle);
    let failed = app.pulls.discussed.as_ref().filter(|it| it.0 == discussion.id).map(|(_, failure)| {
        text(reason::said(failure, texts)).key("failed").font(font::SMALL).color(theme.error).wrap()
    });
    col()
        .key(format!("discussion-{}", discussion.id))
        .w_full()
        .gap(8.0)
        .px(12.0)
        .py(12.0)
        .radius(size::CONTROL_RADIUS)
        .border(1.0, theme.line)
        .child(head)
        .children(said)
        .children(answer)
        .child(acts)
        .children(failed)
}

/// Whether the address leads to a job of GitHub Actions, which has a log.
fn is_job(url: &str) -> bool {
    url.starts_with("https://") && url.contains("/actions/runs/") && url.contains("/job/")
}

fn detail_number(app: &App) -> u64 {
    app.pulls.detail.as_ref().map_or(0, |it| it.0)
}

/// The end of a log, and a button that gives it to an agent.
pub(crate) fn log_view(app: &App, log: Option<&Result<String, Failure>>, asked: String, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let body = match log {
        None => row().key("waiting").child(working(look, theme.muted)),
        Some(Err(failure)) => hint(&reason::said(failure, texts), look).px(0.0),
        Some(Ok(log)) if log.trim().is_empty() => hint(texts.log_empty, look).px(0.0),
        Some(Ok(log)) => {
            let (shown, found, all) = found_lines(log, &app.pulls.log_find.text);
            let written = if found == 0 {
                text(texts.log_nothing_found).key("nothing").font(font::SMALL).color(theme.muted)
            } else {
                text(shown).key("text").font(font::CODE).color(theme.text).selectable(true)
            };
            let lines = col().key("lines").w_full().px(10.0).py(10.0).child(written);
            let lines = lines.max_h(320.0).scroll(rune::ScrollSpec::stick_bottom());
            let find = TextInput::new(&app.pulls.log_find)
                .plain()
                .label(texts.log_find)
                .placeholder(texts.log_find)
                .width(None)
                .on_edit(App::log_find)
                .build(&theme.kit)
                .key("find");
            let counted = (found < all).then(|| {
                let said = texts.log_lines_found.replacen("{}", &found.to_string(), 1).replacen(
                    "{}",
                    &all.to_string(),
                    1,
                );
                text(said).key("counted").font(font::SMALL).color(theme.muted)
            });
            let find = row()
                .key("find-frame")
                .w(260.0)
                .h(size::AROUND)
                .px(8.0)
                .gap(6.0)
                .center_y()
                .radius(size::CONTROL_RADIUS)
                .border(1.0, theme.line)
                .child(icon(&icons::SEARCH, 14.0).color(theme.muted).a11y_hidden())
                .child(find.grow(1.0).min_w(0.0));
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
                .child(
                    row()
                        .key("buttons")
                        .w_full()
                        .gap(8.0)
                        .center_y()
                        .flex_wrap()
                        .child(fix)
                        .child(copy)
                        .child(spacer())
                        .children(counted)
                        .child(find),
                )
        }
    };
    col().key("log").w_full().pl(size::ICON + 8.0).child(body)
}

/// What the user says of the whole, how, and the button that sends it with the comments on the lines.
fn reviewing(app: &App, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let pulls = &app.pulls;
    let summary = TextArea::new(&pulls.summary)
        .plain()
        .label(texts.review_summary)
        .placeholder(texts.review_summary)
        .width(None)
        .auto_grow(1, 6)
        .on_edit(App::summary)
        .build(&theme.kit)
        .key("summary");
    let summary = row()
        .key("summary-frame")
        .w_full()
        .px(8.0)
        .py(4.0)
        .radius(size::CONTROL_RADIUS)
        .border(1.0, theme.line)
        .child(summary.grow(1.0));
    let verdicts = [Verdict::Comment, Verdict::Approve, Verdict::RequestChanges];
    let names = [texts.review_comment, texts.review_approve, texts.review_request_changes];
    let chosen = verdicts.iter().position(|it| *it == pulls.verdict);
    let verdict = SegmentedControl::new(&names, chosen)
        .key("verdict")
        .label(texts.review_kind)
        .width(None)
        .look(theme.segmented())
        .on_pick(move |app: &mut App, at, _| app.pulls.verdict = verdicts[at])
        .build(&theme.kit);
    let comments = pulls.files.comments().len();
    let count = (comments > 0)
        .then(|| text((texts.comments)(comments)).key("count").font(font::UI).color(theme.muted));
    let to_agent = (comments > 0).then(|| {
        button(look, texts.review_to_agent, false, true, move |app: &mut App| {
            app.pull_comments_to_agent(texts)
        })
        .key("to-agent")
    });
    let send = button(look, texts.review_send, true, app.can_send_review(), App::send_review).key("send");
    let verdict = row().key("verdict-row").w_full().max_w(480.0).child(verdict);
    let line = row()
        .key("line")
        .w_full()
        .gap(8.0)
        .center_y()
        .flex_wrap()
        .child(spacer())
        .children(pulls.sending.then(|| working(look, theme.muted)))
        .children(count)
        .children(to_agent)
        .child(send);
    let said = match &pulls.sent {
        Some(Ok(())) => Some(text(texts.review_sent).font(font::SMALL).color(theme.added)),
        Some(Err(failure)) => {
            Some(text(reason::said(failure, texts)).font(font::SMALL).color(theme.error).wrap())
        }
        None => None,
    };
    col()
        .key("review")
        .w_full()
        .px(16.0)
        .py(10.0)
        .gap(8.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], theme.line)
        .child(summary)
        .child(verdict)
        .child(line)
        .children(said.map(|it| it.key("said")))
}

fn part(key: &str, name: &str, rows: Vec<El>, look: &Look) -> El {
    let name = text(name.to_owned()).key("name").font(font::UI_MEDIUM).color(look.theme.text);
    col().key(key.to_owned()).w_full().gap(4.0).child(name).children(rows)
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
    let web = |url: &str| url.starts_with("https://") || url.starts_with("http://");
    Markdown::new(said)
        .key(format!("md-{key}"))
        .selectable(true)
        .scroll_wide(true)
        .style(look.theme.markdown().body_font(font::UI))
        .link_targets(web)
        .on_link_tx(move |_: &mut App, url, tx: &mut Tx| {
            if web(url) {
                drop(tx.open_url(url));
            }
        })
        .build(&look.theme.kit)
}

/// A branch in code letters, with a button that copies its name.
fn branch_chip(key: &str, name: &str, look: &Look) -> El {
    let theme = &look.theme;
    let whole = name.to_owned();
    let copy = icon_button(look, &icons::COPY, look.texts.copy_branch)
        .key("copy")
        .on_press(move |_: &mut App, tx: &mut Tx| tx.copy(whole.clone()));
    row()
        .key(key.to_owned())
        .h(26.0)
        .pl(8.0)
        .gap(2.0)
        .center_y()
        .min_w(0.0)
        .shrink()
        .radius(13.0)
        .fill(theme.raised)
        .child(icon(&icons::GIT_BRANCH, 12.0).color(theme.muted).a11y_hidden())
        .child(
            text(name.to_owned()).key("name").font(font::CODE).color(theme.text).truncate().shrink().pl(4.0),
        )
        .child(copy)
}

/// Five squares that say how much of the change is added and how much removed.
fn diffstat_bar(pull: &Pull, look: &Look) -> El {
    let theme = &look.theme;
    let all = pull.added + pull.removed;
    let added = (pull.added * 5 + all / 2).checked_div(all).map(|it| it.min(5));
    let removed = added.map_or(0, |it| 5 - it);
    let added = added.unwrap_or(0);
    let square = |at: u64| {
        let color = if at < added {
            theme.added
        } else if at < added + removed {
            theme.removed
        } else {
            theme.line
        };
        el().size(7.0, 7.0).radius(1.5).fill(color)
    };
    row().key("bar").gap(2.0).center_y().a11y_hidden().children((0..5).map(square))
}

/// How the checks went, the worst first, as a way to them.
fn checks_summary(pull: &Pull, look: &Look) -> Option<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let checks = pull.checks;
    let (glyph, color, said) = if checks.failed > 0 {
        (&icons::X, theme.error, (texts.checks_failed)(checks.failed as usize))
    } else if checks.pending > 0 {
        (&icons::CIRCLE, theme.attention, (texts.checks_pending)(checks.pending as usize))
    } else if checks.passed > 0 {
        (&icons::CHECK, theme.added, (texts.checks_passed)(checks.passed as usize))
    } else {
        return None;
    };
    Some(
        row()
            .key("checks-summary")
            .h(size::AROUND)
            .px(8.0)
            .gap(6.0)
            .center_y()
            .radius(size::CONTROL_RADIUS)
            .hover_fill(theme.raised)
            .cursor(Cursor::Pointer)
            .role("button")
            .label(said.clone())
            .focusable(true)
            .child(icon(glyph, 14.0).color(color).a11y_hidden())
            .child(text(said).font(font::SMALL_MEDIUM).color(color))
            .on_press(|app: &mut App| app.show_pull_tab(PullTab::Checks)),
    )
}

/// The lines of a log that hold what is searched for, without regard to case, how many those are, and how many
/// lines there are. Nothing searched for finds all.
fn found_lines(log: &str, sought: &str) -> (String, usize, usize) {
    let sought = sought.trim().to_lowercase();
    let all = log.lines().count();
    if sought.is_empty() {
        return (log.to_owned(), all, all);
    }
    let found: Vec<&str> = log.lines().filter(|it| it.to_lowercase().contains(&sought)).collect();
    (found.join("\n"), found.len(), all)
}

#[cfg(test)]
mod tests {
    use super::found_lines;

    #[test]
    fn only_the_lines_that_hold_what_is_sought_are_found() {
        let log = "Compiling\nerror: no\n  ERROR again\nok";
        assert_eq!(found_lines(log, "  "), (log.to_owned(), 4, 4));
        assert_eq!(found_lines(log, "Error"), ("error: no\n  ERROR again".to_owned(), 2, 4));
        assert_eq!(found_lines(log, "missing"), (String::new(), 0, 4));
    }
}
