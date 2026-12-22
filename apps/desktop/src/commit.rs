//! The way of what the open thread did, below its changes: commit, push, pull request, merge.

use crucible_kit::{Look, button, working};
use crucible_proto::{Failure, Merging, Outgoing, Pull, PullState, ThreadId};
use crucible_theme::{font, size};
use rune::{El, TextEdit, Tx, col, icon, row, spacer, text};
use rune_kit::{SegmentedControl, Switch, TextArea};

use crate::app::App;
use crate::pull::signs;
use crate::tabs::Tab;

const FIELD: &str = "commit-message";
const TITLE: &str = "pull-title";
const BODY: &str = "pull-body";
const WAYS: [Merging; 3] = [Merging::Squash, Merging::Merge, Merging::Rebase];

/// How far a commit or a push goes on by itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Onward {
    #[default]
    Stay,
    Push,
    /// To the form for a pull request.
    Open,
}

/// What has not left the open thread's folder, and the message that is being written for it.
#[derive(Default)]
pub struct Leaving {
    pub found: Outgoing,
    pub message: Option<TextEdit>,
    /// A commit or a push is under way.
    pub busy: bool,
    pub onward: Onward,
    /// The pull request that is being written.
    pub pull: Option<Writing>,
    /// How the pull request will be merged, while that is asked.
    pub merging: Option<Merging>,
    pub nothing: TextEdit,
}

#[derive(Default)]
pub struct Writing {
    pub title: TextEdit,
    pub body: TextEdit,
    pub draft: bool,
}

impl App {
    /// The answers may arrive in another order than they were asked for. An older one would take away the message
    /// that is being written.
    pub fn outgoing_answered(&mut self, thread: ThreadId, asked: u64, found: Option<Outgoing>) {
        if self.open == Some(thread) && asked > self.leaving_known {
            self.leaving_known = asked;
            self.show_outgoing(found);
        }
    }

    /// After a commit or a push. What was asked until now may tell of the time before it.
    pub fn outgoing(&mut self, thread: ThreadId, found: Option<Outgoing>) {
        if self.open == Some(thread) {
            self.leaving_known = self.leaving_asked;
            self.show_outgoing(found);
        }
    }

    fn show_outgoing(&mut self, found: Option<Outgoing>) {
        self.review.offer(found.as_ref().map_or(&[], |it| &it.commits));
        match found {
            Some(found) => {
                let leaving = self.leaving.get_or_insert_default();
                if !found.uncommitted {
                    leaving.message = None;
                }
                leaving.found = found;
            }
            None => self.leaving = None,
        }
    }

    /// A commit or a push ended.
    pub fn left(&mut self, thread: ThreadId, result: Result<Option<Outgoing>, Failure>) {
        if self.open == Some(thread)
            && let Some(leaving) = &mut self.leaving
        {
            leaving.busy = false;
            if result.is_err() {
                leaving.onward = Onward::Stay;
            }
        }
        // A push may have opened its pull request or run its checks again.
        if result.is_ok() {
            self.look_at_pull();
        }
        match result {
            Ok(found) => self.outgoing(thread, found),
            Err(problem) => self.problem = Some(problem),
        }
        if self.open == Some(thread) {
            self.look_at_changes();
        }
    }

    /// Whether a model writes what is left empty.
    fn writes(&self) -> bool {
        self.writing.as_ref().is_some_and(|it| it.forge_writer.is_some())
    }

    /// Writes the pull request once everything that goes into it is on the server.
    pub fn go_onward(&mut self, tx: &mut Tx) {
        let waits = |it: &Leaving| it.onward == Onward::Open && !it.busy && it.message.is_none();
        let there = |it: &Leaving| !it.found.uncommitted && it.found.commits.is_empty();
        if self.leaving.as_ref().is_some_and(|it| waits(it) && there(it)) && self.can_open_pull() {
            self.start_pull(tx);
        }
    }

    /// Starts with the thread's title, which says what it was about, unless a model finds something better.
    fn write_message(&mut self, onward: Onward, tx: &mut Tx) {
        let title = self.thread().filter(|_| !self.writes()).map(|it| it.title.clone()).unwrap_or_default();
        if let Some(leaving) = &mut self.leaving {
            leaving.onward = onward;
            leaving.message = Some(TextEdit::new(&title));
            tx.focus_when_shown(FIELD, false);
        }
    }

    fn commit(&mut self, push: bool) {
        let (ready, writes) = (self.can_commit(), self.writes());
        let (Some(thread), Some(link), Some(leaving)) = (self.open, &self.link, &mut self.leaving) else {
            return;
        };
        let message = leaving.message.as_ref().map(|it| it.text.trim());
        let Some(message) = message.filter(|it| writes || !it.is_empty()) else { return };
        if ready {
            link.commit(thread, message.to_owned(), push, writes);
            leaving.busy = true;
            if !push {
                leaving.onward = Onward::Stay;
            }
        }
    }

    /// Shows the changes with the field for the message below them.
    pub fn start_commit(&mut self, onward: Onward, tx: &mut Tx) {
        self.show_changes();
        self.write_message(onward, tx);
    }

    /// Shows what the open thread changed, which is what a pull request is about.
    fn show_changes(&mut self) {
        self.info = false;
        if !self.reviewing {
            self.toggle_review();
        }
        self.turn_to(Tab::Changes);
    }

    /// A single commit already says what it is about. Several are listed below the thread's title. If a model
    /// writes, all of that is its work.
    pub fn start_pull(&mut self, tx: &mut Tx) {
        if let Some(leaving) = &mut self.leaving {
            leaving.onward = Onward::Stay;
        }
        if self.writes() {
            self.show_changes();
            if let Some(leaving) = &mut self.leaving {
                leaving.pull = Some(Writing::default());
                tx.focus_when_shown(TITLE, false);
            }
            return;
        }
        let title = self.thread().map(|it| it.title.clone()).unwrap_or_default();
        // On GitHub this links the pull request with the issue the branch was started for.
        let closes = self.thread().and_then(|it| it.branch.as_deref()).and_then(crate::branch::issue);
        self.show_changes();
        let Some(leaving) = &mut self.leaving else { return };
        let (title, mut body) = match leaving.found.beyond.as_slice() {
            [only] => (only.title.clone(), String::new()),
            all => {
                let lines: Vec<_> = all.iter().rev().map(|it| format!("- {}", it.title)).collect();
                (title, lines.join("\n"))
            }
        };
        if let Some(number) = closes {
            body = if body.is_empty() {
                format!("Closes #{number}")
            } else {
                format!("Closes #{number}\n\n{body}")
            };
        }
        leaving.pull =
            Some(Writing { title: TextEdit::new(&title), body: TextEdit::new(&body), draft: false });
        tx.focus_when_shown(TITLE, false);
    }

    fn open_pull(&mut self) {
        if !self.can_open_pull() {
            return;
        }
        let writes = self.writes();
        let (Some(thread), Some(link), Some(leaving)) = (self.open, &self.link, &mut self.leaving) else {
            return;
        };
        let named = |it: &&Writing| writes || !it.title.text.trim().is_empty();
        let Some(pull) = leaving.pull.as_ref().filter(named) else { return };
        if !leaving.busy {
            let (title, body) = (pull.title.text.trim().to_owned(), pull.body.text.trim().to_owned());
            link.open_pull(thread, title, body, pull.draft, writes);
            leaving.busy = true;
        }
    }

    pub fn start_merge(&mut self) {
        self.show_changes();
        if let Some(leaving) = &mut self.leaving {
            leaving.merging = Some(Merging::default());
        }
    }

    fn merge(&mut self) {
        let Some(pull) = self.unmerged_pull().filter(|it| !it.conflicts) else { return };
        let (number, head) = (pull.number, pull.head.clone());
        if let (Some(thread), Some(link), Some(leaving)) = (self.open, &self.link, &mut self.leaving)
            && let Some(how) = leaving.merging.filter(|_| !leaving.busy)
        {
            link.merge_pull(thread, number, head, how);
            leaving.busy = true;
        }
    }

    pub fn ready_pull(&mut self) {
        let Some(number) = self.unmerged_pull().map(|it| it.number) else { return };
        if let (Some(thread), Some(link), Some(leaving)) = (self.open, &self.link, &mut self.leaving)
            && !leaving.busy
        {
            link.ready_pull(thread, number);
            leaving.busy = true;
        }
    }

    fn pull_title(&mut self) -> &mut TextEdit {
        let leaving = self.leaving.get_or_insert_default();
        leaving.pull.as_mut().map_or(&mut leaving.nothing, |it| &mut it.title)
    }

    fn pull_body(&mut self) -> &mut TextEdit {
        let leaving = self.leaving.get_or_insert_default();
        leaving.pull.as_mut().map_or(&mut leaving.nothing, |it| &mut it.body)
    }

    pub fn push(&mut self) {
        self.push_and(Onward::Stay);
    }

    pub fn push_and(&mut self, onward: Onward) {
        if let (Some(thread), Some(link), Some(leaving)) = (self.open, &self.link, &mut self.leaving)
            && !leaving.busy
        {
            link.push(thread);
            (leaving.busy, leaving.onward) = (true, onward);
        }
    }

    /// Nothing half done is committed.
    pub fn can_commit(&self) -> bool {
        let rests = self.open.is_some_and(|it| self.state.active_turn(it).is_none());
        rests && self.leaving.as_ref().is_some_and(|it| !it.busy)
    }

    fn message(&mut self) -> &mut TextEdit {
        let leaving = self.leaving.get_or_insert_default();
        leaving.message.as_mut().unwrap_or(&mut leaving.nothing)
    }
}

/// Says what has not left yet and what can be done about it. `None` if everything has.
pub fn bar(app: &App, look: &Look) -> Option<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let leaving = app.leaving.as_ref()?;
    let found = &leaving.found;
    found.branch.as_ref()?;
    let unpushed = if found.remote.is_some() { found.commits.len() } else { 0 };
    if leaving.message.is_none() {
        if let Some(writing) = leaving.pull.as_ref().filter(|_| app.can_open_pull()) {
            return Some(opening(leaving, writing, app.writes(), look));
        }
        if let (Some(how), Some(pull)) = (leaving.merging, app.unmerged_pull()) {
            return Some(merging(leaving, how, pull, look));
        }
    }
    let can_open = app.can_open_pull();
    if !found.uncommitted && unpushed == 0 {
        return match app.unmerged_pull() {
            Some(pull) => Some(waiting(leaving, pull, look)),
            None => can_open.then(|| unopened(leaving, look)),
        };
    }
    let signed = found.commits.iter().find(|it| it.credits_agent);
    let bar = col().key("commit").w_full().px(16.0).py(8.0).gap(8.0);
    let note = signed.filter(|_| unpushed > 0).map(|it| {
        text(format!("{} {}", texts.commit_signed, it.title))
            .key("signed")
            .font(font::SMALL)
            .color(theme.muted)
            .wrap()
    });
    let large = large(found, look);
    let guarded = guarded(app, found, look);
    let pushed_large = (unpushed > 0).then(|| in_commits(found, look)).flatten();
    let can_commit = app.can_commit();
    if let Some(message) = &leaving.message {
        let writes = app.writes();
        let written = can_commit && (writes || !message.text.trim().is_empty());
        let input = TextArea::new(message)
            .plain()
            .label(texts.commit_message)
            .placeholder(if writes { texts.written_if_empty } else { texts.commit_message })
            .auto_grow(1, 8)
            .width(None)
            .on_edit(App::message)
            .on_submit(|app: &mut App, _| app.commit(false))
            .build(&theme.kit)
            .key(FIELD);
        let cancel = |app: &mut App| {
            if let Some(leaving) = &mut app.leaving {
                (leaving.message, leaving.onward) = (None, Onward::Stay);
            }
        };
        let push = found.remote.is_some() && signed.is_none();
        let actions = row()
            .key("actions")
            .w_full()
            .gap(8.0)
            .center_y()
            .children(leaving.busy.then(|| working(look, theme.muted)))
            .child(spacer())
            .child(button(look, texts.cancel, false, !leaving.busy, cancel).key("cancel"))
            .child(button(look, texts.commit, !push, written, |app: &mut App| app.commit(false)).key("only"))
            .children(push.then(|| {
                let said = match leaving.onward {
                    Onward::Open => texts.commit_push_pull,
                    _ => texts.commit_and_push,
                };
                button(look, said, true, written, |app: &mut App| app.commit(true)).key("both")
            }));
        let field = row()
            .w_full()
            .px(8.0)
            .py(4.0)
            .radius(size::CONTROL_RADIUS)
            .border(1.0, theme.line)
            .child(input.grow(1.0));
        return Some(
            bar.children(note)
                .children(guarded)
                .children(large)
                .child(field)
                .child(actions)
                .on_escape(move |app: &mut App, _| cancel(app)),
        );
    }
    let uncommitted = found.uncommitted.then(|| texts.uncommitted.to_owned());
    let status = uncommitted.into_iter().chain((unpushed > 0).then(|| (texts.unpushed)(unpushed)));
    let status = status.collect::<Vec<_>>().join(" · ");
    let line = row()
        .key("status")
        .w_full()
        .gap(8.0)
        .center_y()
        .child(text(status).font(font::UI).color(theme.text).truncate().shrink())
        .children(leaving.busy.then(|| working(look, theme.muted)))
        .child(spacer())
        .children((unpushed > 0).then(|| {
            let ready = signed.is_none() && !leaving.busy;
            button(look, texts.push, !found.uncommitted && !can_open, ready, App::push).key("push")
        }))
        .children((can_open && !found.uncommitted).then(|| open_button(leaving, look)))
        .children(found.uncommitted.then(|| {
            button(look, texts.commit, true, can_commit, |app: &mut App, tx: &mut Tx| {
                app.write_message(Onward::Stay, tx)
            })
            .key("write")
        }));
    Some(bar.child(line).children(note).children(guarded).children(large).children(pushed_large))
}

/// What GitHub makes of a push to this branch, and a way around it where the thread can take one.
fn guarded(app: &App, found: &Outgoing, look: &Look) -> Option<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let guard = found.guarded?;
    let branch = found.branch.as_deref()?;
    let (said, color) = if guard.pulls_only {
        (texts.guarded_pulls_only, theme.error)
    } else {
        (texts.guarded_protected, theme.muted)
    };
    let said =
        text(said.replacen("{}", branch, 1)).key("said").font(font::SMALL).color(color).wrap().grow(1.0);
    // A thread in the project's folder can go on in a worktree of its own, taking along what is not committed.
    let thread = app.open.filter(|it| {
        app.can_move_thread(*it) && app.state.threads.get(it).is_some_and(|it| it.branch.is_none())
    });
    let away = thread.map(|id| {
        button(look, texts.guarded_branch_off, false, true, move |app: &mut App| app.ask_to_move(id))
            .key("branch-off")
    });
    Some(row().key("guarded").w_full().gap(8.0).center_y().child(said).children(away))
}

/// The files that GitHub would refuse in commits that are not on the server, which a push would take along.
fn in_commits(found: &Outgoing, look: &Look) -> Option<El> {
    const SHOWN: usize = 3;
    let (theme, texts) = (&look.theme, look.texts);
    let refused: Vec<_> = found.pushed_large.iter().filter(|it| it.refused()).collect();
    if refused.is_empty() {
        return None;
    }
    let named: Vec<_> = refused
        .iter()
        .take(SHOWN)
        .map(|it| format!("{} ({})", it.path, crate::storage::bytes(it.bytes, texts)))
        .collect();
    let more = refused.len().saturating_sub(SHOWN);
    let more = if more > 0 { format!(" +{more}") } else { String::new() };
    Some(
        text(format!("{} {}{more}", texts.large_in_commits, named.join(", ")))
            .key("in-commits")
            .font(font::SMALL)
            .color(theme.error)
            .wrap(),
    )
}

/// The files that GitHub would refuse or warn about, before they are committed. Three at most, with their sizes.
fn large(found: &Outgoing, look: &Look) -> Option<El> {
    const SHOWN: usize = 3;
    let (theme, texts) = (&look.theme, look.texts);
    if !found.uncommitted || found.large.is_empty() {
        return None;
    }
    let line = |refused: bool| {
        let files: Vec<_> = found.large.iter().filter(|it| it.refused() == refused).collect();
        (!files.is_empty()).then(|| {
            let named: Vec<_> = files
                .iter()
                .take(SHOWN)
                .map(|it| format!("{} ({})", it.path, crate::storage::bytes(it.bytes, texts)))
                .collect();
            let more = files.len().saturating_sub(SHOWN);
            let more = if more > 0 { format!(" +{more}") } else { String::new() };
            let (said, color) =
                if refused { (texts.large_refused, theme.error) } else { (texts.large_warned, theme.muted) };
            text(format!("{said} {}{more}", named.join(", ")))
                .key(if refused { "refused" } else { "warned" })
                .font(font::SMALL)
                .color(color)
                .wrap()
        })
    };
    Some(col().key("large").w_full().gap(4.0).children(line(true)).children(line(false)))
}

/// The field and the buttons that a step needs to be told more.
fn step(look: &Look, leaving: &Leaving, parts: Vec<El>, before: Option<El>, after: Vec<El>) -> El {
    let cancel = |app: &mut App| {
        if let Some(leaving) = &mut app.leaving {
            leaving.pull = None;
            leaving.merging = None;
        }
    };
    let actions = row()
        .key("actions")
        .w_full()
        .gap(8.0)
        .center_y()
        .children(before)
        .children(leaving.busy.then(|| working(look, look.theme.muted)))
        .child(spacer())
        .child(button(look, look.texts.cancel, false, !leaving.busy, cancel).key("cancel"))
        .children(after);
    let bar = col().key("commit").w_full().px(16.0).py(8.0).gap(8.0);
    bar.children(parts).child(actions).on_escape(move |app: &mut App, _| cancel(app))
}

/// Writing a pull request.
fn opening(leaving: &Leaving, writing: &Writing, writes: bool, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let framed = |input: El| {
        let frame = row().w_full().px(8.0).py(4.0).radius(size::CONTROL_RADIUS).border(1.0, theme.line);
        frame.child(input.grow(1.0))
    };
    let field = |edit: &TextEdit, label: &str| {
        let hint = if writes { format!("{label}. {}", texts.written_if_empty) } else { label.to_owned() };
        TextArea::new(edit).plain().label(label).placeholder(hint).width(None)
    };
    let title = field(&writing.title, texts.pull_title)
        .auto_grow(1, 3)
        .on_edit(App::pull_title)
        .on_submit(|app: &mut App, _| app.open_pull())
        .build(&theme.kit)
        .key(TITLE);
    let body = field(&writing.body, texts.pull_body)
        .auto_grow(3, 12)
        .on_edit(App::pull_body)
        .build(&theme.kit)
        .key(BODY);
    let found = &leaving.found;
    let way = [&found.branch, &found.onto].map(|it| it.as_deref().unwrap_or_default()).join(" → ");
    let way = text(way).key("way").font(font::SMALL).color(theme.muted).truncate();
    let draft = Switch::new(writing.draft)
        .key("draft")
        .label(texts.as_draft)
        .on_toggle(|app: &mut App| {
            if let Some(writing) = app.leaving.as_mut().and_then(|it| it.pull.as_mut()) {
                writing.draft = !writing.draft;
            }
        })
        .build(&theme.kit)
        .min_h(size::TARGET)
        .center_y();
    let written = !leaving.busy && (writes || !writing.title.text.trim().is_empty());
    let open = button(look, texts.create, true, written, App::open_pull).key("open");
    step(look, leaving, vec![way, framed(title), framed(body)], Some(draft), vec![open])
}

/// Asking how to merge, because nobody takes that back with a click.
fn merging(leaving: &Leaving, how: Merging, pull: &Pull, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let question = texts.merge_into.replacen("{}", &format!("#{}", pull.number), 1);
    let question = text(question.replacen("{}", &pull.base, 1)).key("question").font(font::UI).wrap();
    let notes = [
        (pull.conflicts, texts.pull_conflicts.replacen("{}", &pull.base, 1), theme.error),
        (pull.checks.failed > 0, (texts.checks_failed)(pull.checks.failed as usize), theme.error),
        (pull.checks.pending > 0, (texts.checks_pending)(pull.checks.pending as usize), theme.attention),
    ];
    let notes = notes.into_iter().filter(|it| it.0).enumerate().map(|(at, (_, said, color))| {
        text(said).key(format!("note-{at}")).font(font::SMALL).color(color).wrap()
    });
    let names = [texts.merge_squash, texts.merge_commit, texts.merge_rebase];
    let ways = SegmentedControl::new(&names, WAYS.iter().position(|it| *it == how))
        .key("how")
        .label(texts.merge)
        .fit()
        .look(theme.segmented())
        .on_pick(|app: &mut App, at, _| {
            if let Some(leaving) = &mut app.leaving {
                leaving.merging = Some(WAYS[at]);
            }
        })
        .build(&theme.kit);
    let ready = !leaving.busy && !pull.conflicts;
    let merge = button(look, texts.merge, true, ready, App::merge).key("merge");
    let parts = std::iter::once(question.color(theme.text)).chain(notes).chain([ways]).collect();
    step(look, leaving, parts, None, vec![merge])
}

/// Everything is on the server, and the pull request waits for somebody.
fn waiting(leaving: &Leaving, pull: &Pull, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let (glyph, color, mark, label) = signs(pull, look);
    let next = if pull.state == PullState::Draft {
        button(look, texts.pull_ready, true, !leaving.busy, App::ready_pull).key("ready")
    } else {
        button(look, texts.merge, true, !leaving.busy, App::start_merge).key("merge")
    };
    let title = text(format!("#{} {}", pull.number, pull.title));
    let line = status(look, leaving)
        .child(icon(glyph, size::ICON).color(color).label(label))
        .child(title.key("title").font(font::UI).color(theme.text).truncate().shrink())
        .children(mark.map(|it| it.key("checks").a11y_hidden()));
    col().key("commit").w_full().px(16.0).py(8.0).child(line.child(spacer()).child(next))
}

/// Everything is on the server, but nobody was asked to take it.
fn unopened(leaving: &Leaving, look: &Look) -> El {
    let said = text((look.texts.without_pull)(leaving.found.beyond.len()));
    let said = said.font(font::UI).color(look.theme.text).truncate().shrink();
    let line = status(look, leaving).child(said).child(spacer()).child(open_button(leaving, look));
    col().key("commit").w_full().px(16.0).py(8.0).child(line)
}

fn status(look: &Look, leaving: &Leaving) -> El {
    let line = row().key("status").w_full().gap(8.0).center_y();
    line.children(leaving.busy.then(|| working(look, look.theme.muted)))
}

fn open_button(leaving: &Leaving, look: &Look) -> El {
    button(look, look.texts.create_pull, true, !leaving.busy, App::start_pull).key("pull")
}
