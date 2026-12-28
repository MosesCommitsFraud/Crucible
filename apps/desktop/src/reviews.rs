//! What agents finished and the user did not review yet, over all projects, on a page of its own.

use std::collections::{HashMap, HashSet};

use crucible_kit::{Button, Kind, Look, empty};
use crucible_proto::{Changes, PullState, Span, Thread, ThreadId, Time, Turn, TurnId, TurnState};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, ScrollSpec, Tx, col, icon, row, spacer, text};

use crate::app::App;
use crate::emblem::emblem;
use crate::others::Thing;
use crate::overview::{self, Shelf, Status};
use crate::tabs::Tab;
use crate::way::Board;

/// Between the page and the edges of its place, and how wide it gets.
const SIDE: f32 = 30.0;
const WIDEST: f32 = 1164.0;
/// An answer that takes longer does not hold up the others.
const PATIENCE: Time = 30_000;

/// How much there is to review.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Weight {
    pub files: usize,
    pub added: usize,
    pub removed: usize,
}

impl Weight {
    pub fn of(changes: Changes) -> Self {
        let mut review = crucible_diff::Review::new(false);
        review.show(Some(changes));
        let (added, removed) = review.totals().unwrap_or_default();
        Self { files: review.files().len(), added, removed }
    }
}

#[derive(Default)]
pub struct Reviews {
    /// What a thread had changed after a turn, or `None` where that could not be found out.
    known: HashMap<ThreadId, (TurnId, Option<Weight>)>,
    /// What is asked for, and since when. One after another, since each starts Git.
    asked: Option<(ThreadId, TurnId, Time)>,
}

/// A thread whose agent is done.
pub struct Ready<'a> {
    thread: &'a Thread,
    ended: Time,
    weight: Option<Weight>,
}

/// The turn a thread is done with, if nobody reviewed what came of it.
fn done<'a>(app: &'a App, thread: &Thread) -> Option<(&'a Turn, Time)> {
    let turn = app.state.turns.get(&thread.id).filter(|it| it.state == TurnState::Finished)?;
    let idle = matches!(overview::status(app, thread), Status::Idle(_)) && thread.gone.is_none();
    let new = app.list.reviewed.get(&thread.id) != Some(&turn.id);
    (idle && new).then_some((turn, turn.ended?))
}

/// Those that may have something to review, the newest first. In a folder that several work in, the changes are said of
/// the last one.
fn finished(app: &App) -> Vec<(&Thread, &Turn, Time)> {
    let all = overview::threads(app, Shelf::Active).into_iter();
    let mut all: Vec<_> = all.filter_map(|it| done(app, it).map(|(turn, ended)| (it, turn, ended))).collect();
    all.sort_by_key(|it| std::cmp::Reverse(it.2));
    let mut folders = HashSet::new();
    all.retain(|(it, ..)| {
        let first = it.branch.is_some() || folders.insert((app.home_of(Thing::Thread(it.id)), &it.workdir));
        first || is_open(app, it) == Some(true)
    });
    all
}

/// Whether the pull request of a thread still waits, if it has one.
fn is_open(app: &App, thread: &Thread) -> Option<bool> {
    app.pull_of(thread).map(|it| matches!(it.state, PullState::Open | PullState::Draft))
}

fn weight(app: &App, thread: &Thread, turn: &Turn) -> Option<Option<Weight>> {
    app.reviews.known.get(&thread.id).filter(|it| it.0 == turn.id).map(|it| it.1)
}

/// What waits for a review.
pub fn ready(app: &App) -> Vec<Ready<'_>> {
    let waits = |(thread, turn, ended): (_, &Turn, _)| {
        let known = weight(app, thread, turn);
        let weight = known.flatten().filter(|it| it.files > 0);
        let waits = match is_open(app, thread) {
            Some(open) => open,
            // A worktree is there to change something. In the folder of the project nobody knows before it was asked.
            None if thread.branch.is_some() => weight.is_some() || known.is_none_or(|it| it.is_none()),
            None => weight.is_some(),
        };
        waits.then_some(Ready { thread, ended, weight })
    };
    finished(app).into_iter().filter_map(waits).collect()
}

impl App {
    pub fn show_reviews(&mut self) {
        if self.board != Some(Board::Reviews) {
            self.show_board(Board::Reviews);
            self.weigh_reviews((self.clock)());
        }
    }

    /// Asks what the threads changed while the page is there.
    pub fn weigh_reviews(&mut self, now: Time) {
        let waits = self.reviews.asked.is_some_and(|it| now < it.2 + PATIENCE);
        if self.board != Some(Board::Reviews) || waits {
            return;
        }
        let next = finished(self).into_iter().find(|(it, turn, _)| weight(self, it, turn).is_none());
        let next = next.map(|(it, turn, _)| {
            // A worktree is the thread's alone, so all that is in it is its work.
            let span = if it.branch.is_some() { Span::All } else { Span::Turn { turn: turn.id } };
            (it.id, turn.id, span)
        });
        self.reviews.asked = None;
        let (Some((thread, turn, span)), Some(link)) = (next, &self.link) else { return };
        link.weigh(thread, turn, span);
        self.reviews.asked = Some((thread, turn, now));
    }

    pub fn reviews_weighed(&mut self, thread: ThreadId, turn: TurnId, weight: Option<Weight>) {
        self.reviews.known.insert(thread, (turn, weight));
        if self.reviews.asked.is_some_and(|it| (it.0, it.1) == (thread, turn)) {
            self.reviews.asked = None;
            self.weigh_reviews((self.clock)());
        }
    }

    /// The user has seen what came of it. The next turn of the thread asks again.
    fn note_reviewed(&mut self, thread: ThreadId) {
        let Some(turn) = self.state.turns.get(&thread).map(|it| it.id) else { return };
        let threads = &self.state.threads;
        self.list.reviewed.retain(|it, _| threads.contains_key(it));
        self.list.reviewed.insert(thread, turn);
    }

    /// Opens the thread with what it changed beside it.
    fn review_thread(&mut self, thread: ThreadId) {
        self.open(thread);
        self.leave_looked();
        self.show_beside(Tab::Changes);
        if self.review.source() != &crucible_diff::Source::Thread {
            self.choose_changes(crucible_diff::Source::Thread);
        }
    }
}

pub fn page(app: &App, look: &Look) -> Option<El> {
    if app.board != Some(Board::Reviews) {
        return None;
    }
    let (texts, all) = (look.texts, ready(app));
    let body = if all.is_empty() {
        vec![empty(look, &icons::FILE_DIFF, texts.no_reviews, texts.no_reviews_yet, None)]
    } else {
        all.iter().map(|it| line(app, it, look)).collect()
    };
    let body = col().key("middle").w_full().max_w(WIDEST).px(SIDE).pt(24.0).pb(48.0).gap(4.0).children(body);
    let page = col().key("reviews-page").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec::default());
    Some(page.child(row().key("center").w_full().justify_center().child(body)))
}

/// A thread with where it worked and how much it changed.
fn line(app: &App, ready: &Ready, look: &Look) -> El {
    let (t, texts, thread) = (&look.theme.t, look.texts, ready.thread);
    let id = thread.id;
    let project = overview::project(app, thread);
    let small = |said: String| text(said).font(font::TINY).color(t.muted_foreground);
    let machine = (!app.others.all.is_empty()).then(|| app.name_of(&app.home_of(Thing::Thread(id))));
    let branch = thread.branch.clone().map(|it| {
        let sign = icon(&icons::GIT_BRANCH, 12.0).color(t.muted_foreground).a11y_hidden();
        let name = small(it).font(font::TINY.mono()).truncate().shrink();
        row().key("branch").min_w(0.0).shrink().gap(4.0).center_y().child(sign).child(name)
    });
    let pull = app.pull_of(thread).map(|it| {
        let (glyph, ink, mark, _) = crate::pull::signs_of(it.number, it.state, it.checks, look);
        let sign = icon(glyph, 12.0).color(ink).a11y_hidden();
        let pull = row().key("pull").gap(4.0).center_y().child(sign);
        pull.child(small(format!("#{}", it.number))).children(mark.map(El::a11y_hidden))
    });
    let meta = row()
        .key("about")
        .w_full()
        .gap(6.0)
        .center_y()
        .children(project.map(|it| small(it.name.clone()).key("project").truncate().shrink()))
        .children(machine.map(|it| small(it).key("machine").truncate().shrink()))
        .children(branch)
        .children(pull)
        .child(spacer())
        .children(ready.weight.map(|it| small((texts.files)(it.files)).key("files")))
        .child(small(overview::ago(ready.ended, app.now, texts)).key("time"));
    let title = if thread.title.is_empty() { texts.new_thread } else { &thread.title };
    let sums = ready.weight.map(|it| crucible_diff::sums(look, it.added, it.removed).key("sums"));
    let head = row()
        .key("head")
        .w_full()
        .gap(12.0)
        .center_y()
        .child(
            text(title.to_owned())
                .key("title")
                .font(font::UI)
                .color(t.foreground)
                .truncate()
                .min_w(0.0)
                .shrink(),
        )
        .child(spacer())
        .children(sums);
    let words = col().key("words").grow(1.0).min_w(0.0).child(head).child(meta);
    let check =
        Button::sign(&icons::CHECK, texts.mark_reviewed).kind(Kind::GhostMuted).help(texts.mark_reviewed);
    let sign = project.map(|it| emblem(app, it, look, size::ICON));
    let sign = sign.unwrap_or_else(|| row().size(size::ICON, size::ICON));
    row()
        .key(id.to_string())
        .w_full()
        .px(12.0)
        .py(10.0)
        .gap(12.0)
        .center_y()
        .radius(6.0)
        .hover(look.theme.calm.rest)
        .hover_group()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(title.to_owned())
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .child(sign)
        .child(words)
        .child(check.build(look, move |app: &mut App| app.note_reviewed(id)).key("reviewed"))
        .on_press(move |app: &mut App, _: &mut Tx| app.review_thread(id))
}
