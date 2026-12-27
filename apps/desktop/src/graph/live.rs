//! What goes on in a project right now: who works, which pull requests wait, and what came last. Above the line that
//! says "now" stands what is still to come into the usual branch, and below it what happened, the newest first.

use crucible_diff::{Touched, touched};
use crucible_kit::{Look, clock};
use crucible_proto::{
    Changes, Failure, LinkKey, Logged, ProjectId, Pull, PullDetail, PullState, Thread, ThreadId, Time,
};
use crucible_theme::{font, icons, size};
use rune::{Cursor, Curve, Easing, El, Icon, Transition, Tx, col, icon, row, text};

use super::layout::Gone;
use super::{LANES, Shown, Standing, draw, own_name, worker};
use crate::app::App;
use crate::history::{self, SIGN};
use crate::link::PullsAsked;
use crate::overview;
use crate::project::{Listed, hint};
use crate::reason;

mod card;
mod model;
mod paint;

use model::{Kind, Map, Waits, Works};

/// How often Git is asked while it is in sight. The end of a turn is asked about at once.
const AGAIN: Time = 20_000;
/// The same for the pull requests, for which a server is asked.
const PULLS_AGAIN: Time = 60_000;
/// An answer that took so long does not come any more.
const LOST: Time = 120_000;
/// So many pull requests stand above the line. The rest is on their own page.
const MOST: usize = 8;
/// What the rows beside the opened pull request fade to.
const ASIDE: f32 = 0.35;
/// How strong the line of now is.
const LINE: f32 = 0.5;
/// How a row comes, goes and makes room.
const MOVES: Curve = Curve::tween(0.22, Easing::cubic(0.2, 0.8, 0.2, 1.0));

/// What is kept for it besides the branches.
#[derive(Default)]
pub struct Live {
    /// When Git was asked last, and when the forge was.
    pub asked: Time,
    pub asked_pulls: Time,
    /// Which pull requests are asked for and have not come yet.
    pub awaited: Vec<PullsAsked>,
    /// All that ended lately are known, so only new ones are asked for.
    pub whole: bool,
    /// Work ended since Git was asked.
    pub stale: bool,
    pub open: Option<Opened>,
}

/// The pull request whose card is open.
pub struct Opened {
    pub number: u64,
    /// Its last commit when it was asked about. With another one it is asked about again.
    head: String,
    files: Option<Result<Vec<Touched>, Failure>>,
    /// Why nothing more is known of it.
    failed: Option<Failure>,
}

impl App {
    pub fn sees_live(&self) -> bool {
        if self.sees_pull_graph() {
            return self.history_project().is_some();
        }
        let history = &self.history;
        history.graph.shown == Shown::Live
            && self.listed == Some(Listed::History)
            && (self.open, self.board, self.page) == (None, None, None)
            && history.file.is_none()
            && history.viewing.is_none()
    }

    /// Asks again now and then while it is in sight.
    pub fn keep_live(&mut self, now: Time, tx: &mut Tx) {
        if !self.sees_live() || self.link.is_none() {
            return;
        }
        let graph = &mut self.history.graph;
        if graph.asking && now.saturating_sub(graph.live.asked) >= LOST {
            graph.asking = false;
        }
        if now.saturating_sub(graph.live.asked_pulls) >= LOST {
            graph.live.awaited.clear();
        }
        let (git, pulls) = due(&self.history.graph.live, now);
        if git && !self.history.graph.asking {
            self.ask_for_graph();
        }
        if pulls && self.history.graph.live.awaited.is_empty() {
            self.ask_for_graph_pulls();
        }
        let live = &self.history.graph.live;
        let next = (live.asked + AGAIN).min(live.asked_pulls + PULLS_AGAIN);
        tx.wake_after(std::time::Duration::from_millis(next.saturating_sub(now).max(500)));
    }

    /// The turn of a thread ended, so its branch may have new commits.
    pub fn live_worked(&mut self, thread: ThreadId) {
        let project = self.state.threads.get(&thread).and_then(|it| it.project);
        if project.is_some() && project == self.history_project() {
            self.history.graph.live.stale = true;
        }
    }

    /// Something was done with a pull request from here or from its line.
    pub fn live_changed(&mut self, (project, number): (ProjectId, u64), state: PullState) {
        if self.history_project() != Some(project) {
            return;
        }
        let graph = &mut self.history.graph;
        graph.pulls.iter_mut().filter(|it| it.number == number).for_each(|it| it.state = state);
        // The usual branch has another commit then, which the server has first.
        graph.live.asked_pulls = 0;
    }

    /// Opens the card of a pull request, or closes it again.
    pub fn open_live(&mut self, number: u64) {
        let live = &mut self.history.graph.live;
        if live.open.take().is_none_or(|it| it.number != number) {
            live.open = Some(Opened { number, head: String::new(), files: None, failed: None });
            self.ask_about_opened();
        }
    }

    fn ask_about_opened(&mut self) {
        let Some(project) = self.history_project() else { return };
        let graph = &mut self.history.graph;
        let Some(opened) = &mut graph.live.open else { return };
        let Some(pull) = graph.pulls.iter().find(|it| it.number == opened.number) else { return };
        opened.head.clone_from(&pull.head);
        opened.failed = None;
        let number = opened.number;
        if let Some(link) = &self.link {
            link.pull_diff(project, number, None);
        }
        let now = (self.clock)();
        self.ask_ahead(LinkKey { project, issue: false, number }, now);
    }

    /// The list of pull requests is new, and the opened one may have other commits.
    pub fn live_pulls_known(&mut self) {
        let graph = &self.history.graph;
        let Some(opened) = &graph.live.open else { return };
        match graph.pulls.iter().find(|it| it.number == opened.number) {
            Some(pull) if pull.head != opened.head => self.ask_about_opened(),
            _ => {}
        }
    }

    fn opened_live(&mut self, (project, number): (ProjectId, u64)) -> Option<&mut Opened> {
        let here = self.history_project() == Some(project);
        self.history.graph.live.open.as_mut().filter(|it| here && it.number == number)
    }

    pub fn live_detail_known(&mut self, of: (ProjectId, u64), found: &Result<PullDetail, Failure>) {
        if let Some(opened) = self.opened_live(of) {
            opened.failed = found.as_ref().err().cloned();
        }
    }

    pub fn live_diff_known(&mut self, of: (ProjectId, u64), found: &Result<Changes, Failure>) {
        if let Some(opened) = self.opened_live(of) {
            opened.files = Some(found.as_ref().map(|it| touched(&it.patch)).map_err(Clone::clone));
        }
    }
}

/// Whether Git and the forge are to be asked again.
fn due(live: &Live, now: Time) -> (bool, bool) {
    let past = |at: Time, pause| now.saturating_sub(at) >= pause;
    (live.stale || past(live.asked, AGAIN), past(live.asked_pulls, PULLS_AGAIN))
}

/// The threads of the project that work right now, the one that began first at the top.
fn busy(app: &App) -> Vec<(&Thread, Time)> {
    let project = app.history_project();
    let threads = app.state.threads.values().filter(|it| project.is_some() && it.project == project);
    let mut all: Vec<_> =
        threads.filter_map(|it| Some((it, app.state.active_turn(it.id)?.started))).collect();
    all.sort_by_key(|(thread, since)| (*since, thread.id));
    all
}

/// The open pull requests into the usual branch, the newest first. Without a branch to go by, all of them.
fn waiting<'a>(app: &'a App, usual: Option<&str>) -> Vec<&'a Pull> {
    let open = |it: &&Pull| matches!(it.state, PullState::Open | PullState::Draft);
    let into = |it: &&Pull| usual.is_none_or(|usual| it.base == usual);
    let mut all: Vec<_> = app.history.graph.pulls.iter().filter(open).filter(into).collect();
    all.sort_by_key(|it| std::cmp::Reverse((it.created, it.number)));
    all
}

pub fn list(app: &App, look: &Look) -> Vec<El> {
    let texts = look.texts;
    let nothing = super::Found::default();
    let (found, trouble) = match &app.history.graph.known {
        // Only the first look has nothing to show.
        None => return vec![head(app, None, 0, look)],
        Some(Err(failure)) => (&nothing, Some(reason::said(failure, texts))),
        Some(Ok(found)) => (found, found.commits.is_empty().then(|| texts.no_history.to_owned())),
    };
    let usual = found.branches.iter().find(|it| it.usual).map(own_name);
    let (pulls, busy, all) = (waiting(app, usual), busy(app), app.standings(found));
    let shown = &pulls[..pulls.len().min(MOST)];
    let on_branches: Vec<Works> = busy.iter().map(|(it, _)| Works { branch: it.branch.as_deref() }).collect();
    let waits: Vec<Waits> = shown.iter().map(|it| Waits { number: it.number }).collect();
    let landed = super::landed(&found.commits, &app.history.graph.pulls, &all);
    let gone: Vec<Gone> = landed.iter().map(|it| it.way).collect();
    let map = Map::new(&found.commits, &all, &gone, (&waits, &on_branches), LANES);

    let opened = app.history.graph.live.open.as_ref();
    let opened = opened.filter(|it| shown.iter().any(|pull| pull.number == it.number));
    let faded = |it: El, number: Option<u64>| {
        let aside = opened.is_some_and(|it| Some(it.number) != number);
        it.opacity(if aside { ASIDE } else { 1.0 })
    };
    let mut rows = vec![head(app, usual, pulls.len(), look)];
    for (at, pull) in shown.iter().enumerate() {
        let opened = opened.filter(|it| it.number == pull.number);
        let graph = paint::waits(&map, at, opened.map(|_| ASIDE), look);
        rows.push(faded(card::row_of(app, pull, opened, graph, &map, look), Some(pull.number)));
    }
    if let Some(project) = app.history_project().filter(|_| pulls.len() > MOST) {
        let more = row()
            .key("more-pulls")
            .h(size::ROW)
            .ml(paint::wide(&map) + 18.0)
            .px(8.0)
            .center_y()
            .radius(size::CONTROL_RADIUS)
            .hover_fill(look.theme.calm.rest)
            .cursor(Cursor::Pointer)
            .role("button")
            .focusable(true)
            .child(small((texts.more_pulls)(pulls.len() - MOST), look))
            .on_press(move |app: &mut App| {
                app.show_pulls_of(project);
                app.show_pull_graph(false);
            });
        rows.push(faded(more, None));
    }
    rows.push(faded(now_line(app, &map, look), None));
    let working = busy.iter().zip(&map.working);
    rows.extend(working.map(|((thread, since), line)| {
        faded(works(app, thread, *since, paint::works(&map, *line, look), *line, &map, look), None)
    }));
    let tips = |id: &str| all.iter().filter(|it| it.branch.tip == id).collect::<Vec<_>>();
    let pieces = map.layout.pieces();
    rows.extend(map.layout.rows.iter().zip(&map.layout.dots).zip(pieces).zip(&map.kinds).map(
        |(((at, dot), pieces), kind)| {
            let commit = &found.commits[*at];
            let merges = commit.parents.len() > 1;
            let node = if merges { draw::Node::Merge } else { draw::Node::Commit };
            let graph = draw::row(pieces, *dot, node, &map.layout, look);
            let branch = map.layout.lines[dot.line].branch.map(|it| own_name(all[map.given[it]].branch));
            let ink = draw::ink(map.layout.lines[dot.line].tone, look);
            let came = landed.iter().position(|it| it.way.into == *at);
            let (branch, ink) = match came {
                Some(at) => {
                    let ink = map.layout.sides[at].map_or(look.theme.muted, |it| draw::ink(it.tone, look));
                    (Some(landed[at].pull.branch.as_str()), ink)
                }
                None => (branch, ink),
            };
            let pull = came.map(|at| landed[at].pull.number);
            let of = Happened { commit, kind: *kind, branch, ink, pull, tips: tips(&commit.id) };
            faded(happened(app, &of, graph, look), None)
        },
    ));
    rows.extend(trouble.map(|it| hint(&it, look)));
    rows
}

fn small(said: impl Into<String>, look: &Look) -> El {
    text(said.into()).font(font::SMALL).color(look.theme.muted)
}

/// How a row comes and goes. With less motion it is there or not.
fn moves(it: El) -> El {
    it.transition(Transition::opacity()).transition_motion(MOVES, MOVES).frame_motion(MOVES)
}

/// The usual branch, how many pull requests wait for it, and how many threads work.
fn head(app: &App, usual: Option<&str>, waiting: usize, look: &Look) -> El {
    let (theme, texts, count) = (&look.theme, look.texts, busy(app).len());
    let said = if count == 0 { texts.nobody_works.to_owned() } else { (texts.working_now)(count) };
    let works = row()
        .key("working")
        .gap(8.0)
        .center_y()
        .children((count > 0).then(|| crucible_kit::Dots::Busy.live(SIGN, theme.text)))
        .child(text(said).font(font::SMALL).color(if count > 0 { theme.text } else { theme.muted }));
    let pulls = (waiting > 0).then(|| {
        row()
            .key("waiting")
            .gap(6.0)
            .center_y()
            .child(text(texts.pull_requests).font(font::SMALL_MEDIUM).color(theme.text))
            .child(small(waiting.to_string(), look))
    });
    row()
        .key("live-head")
        .w_full()
        .min_h(size::ROW)
        .px(10.0)
        .gap(12.0)
        .center_y()
        .flex_wrap()
        .children(usual.map(|it| pill(it, theme.muted, look).key("usual")))
        .children(pulls)
        .child(rune::spacer())
        .child(works)
}

/// The name of a branch in the colour of its line.
pub(super) fn pill(name: &str, ink: rune::Color, look: &Look) -> El {
    row()
        .key("branch")
        .h(20.0)
        .px(6.0)
        .gap(4.0)
        .center_y()
        .min_w(0.0)
        .max_w(200.0)
        .shrink()
        .radius(size::SMALL_ROW_RADIUS)
        .fill(look.theme.calm.rest)
        .child(icon(&icons::GIT_BRANCH, 12.0).color(ink).a11y_hidden())
        .child(text(name.to_owned()).font(font::SMALL).color(ink).truncate())
}

fn now_line(app: &App, map: &Map, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let time = clock(texts, app.now, app.now);
    let said = row()
        .key("time")
        .h(20.0)
        .px(8.0)
        .gap(6.0)
        .center_y()
        .radius(size::SMALL_ROW_RADIUS)
        .fill(theme.t.primary.alpha(if theme.dark { 0.35 } else { 0.14 }))
        .child(text(texts.right_now).font(font::SMALL_MEDIUM).color(theme.text))
        .child(text(time).key("clock").font(font::even(font::SMALL)).color(theme.text));
    let line = rune::el().key("line").h(1.0).grow(1.0).fill(theme.t.primary.alpha(LINE));
    let line = row()
        .key("now")
        .w_full()
        .h(paint::NOW)
        .pr(10.0)
        .pl(10.0)
        .center_y()
        .child(paint::now(map, look))
        .child(said)
        .child(line);
    line.frame_motion(MOVES)
}

/// A thread that works, at the top of the line of its branch.
fn works(
    app: &App,
    thread: &Thread,
    since: Time,
    graph: El,
    line: Option<usize>,
    map: &Map,
    look: &Look,
) -> El {
    let (theme, id) = (&look.theme, thread.id);
    let ink = line.map_or(theme.muted, |it| draw::ink(map.layout.lines[it].tone, look));
    let title = text(thread.title.clone()).key("title").font(font::UI).color(theme.text).truncate();
    let lasts = small(overview::lasting(since, app.now), look).key("since");
    let second = row()
        .key("second")
        .w_full()
        .h(size::TARGET)
        .gap(8.0)
        .center_y()
        .child(small(look.texts.works, look).key("works"))
        .children(thread.branch.as_deref().map(|it| pill(it, ink, look)));
    let first =
        row().key("first").w_full().gap(8.0).center_y().child(title.grow(1.0).min_w(0.0)).child(lasts);
    let place = pressable(format!("works-{id}"), look)
        .label(format!("{}: {}", look.texts.works, thread.title))
        .on_press(move |app: &mut App| app.go_to(id))
        .child(graph)
        .child(col().key("words").grow(1.0).min_w(0.0).child(first).child(second));
    moves(place)
}

fn pressable(key: String, look: &Look) -> El {
    row()
        .key(key)
        .w_full()
        .h(draw::ROW)
        .px(10.0)
        .gap(8.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover_fill(look.theme.calm.rest)
        .cursor(Cursor::Pointer)
        .role("button")
        .focusable(true)
}

/// A commit with what it means for the project.
struct Happened<'a> {
    commit: &'a Logged,
    kind: Kind,
    branch: Option<&'a str>,
    ink: rune::Color,
    /// The pull request that it brought in as one.
    pull: Option<u64>,
    /// The branches that end here.
    tips: Vec<&'a Standing<'a>>,
}

fn sign(kind: Kind, look: &Look) -> (&'static Icon, rune::Color, &'static str) {
    let (theme, texts) = (&look.theme, look.texts);
    match kind {
        Kind::Commit => (&icons::GIT_COMMIT, theme.muted, texts.one_commit),
        Kind::Began => (&icons::GIT_BRANCH, theme.muted, texts.branch_began),
        Kind::CaughtUp => (&icons::ARROW_DOWN, theme.muted, texts.caught_up),
        Kind::Merged => (&icons::GIT_MERGE, crate::pull::tone(PullState::Merged, look), texts.pulls_merged),
    }
}

fn happened(app: &App, it: &Happened, graph: El, look: &Look) -> El {
    let (theme, commit) = (&look.theme, it.commit);
    let (glyph, color, words) = sign(it.kind, look);
    let kind = row()
        .key("kind")
        .gap(4.0)
        .center_y()
        .child(icon(glyph, SIGN).color(color).a11y_hidden())
        .child(small(words, look));
    let title = text(commit.title.clone()).key("title").font(font::UI).color(theme.text).truncate();
    let first = row().key("first").w_full().gap(8.0).center_y().child(title.grow(1.0).min_w(0.0)).child(kind);
    // A thread that works stands at the top already.
    let rests = |it: &&Thread| app.state.active_turn(it.id).is_none();
    let threads = it.tips.iter().flat_map(|it| it.threads.iter().copied()).filter(rests).take(1);
    let second = row()
        .key("second")
        .w_full()
        .h(size::TARGET)
        .gap(8.0)
        .center_y()
        .child(small(commit.author.clone(), look).key("author").truncate().shrink())
        .children(it.branch.map(|name| pill(name, it.ink, look)))
        .children(threads.map(|it| worker(app, it, look)))
        .child(rune::spacer())
        .child(small(overview::ago(commit.at, app.now, look.texts), look).key("when"));
    let (id, pull) = (commit.id.clone(), it.pull.zip(app.history_project()));
    let place = pressable(format!("live-{}", history::short(&commit.id)), look)
        .label(format!("{words}: {}", commit.title))
        .on_press(move |app: &mut App| match pull {
            Some((number, project)) => app.go_to_pull(project, number),
            None => app.visit_commit(id.clone()),
        })
        .child(graph)
        .child(col().key("words").grow(1.0).min_w(0.0).child(first).child(second));
    moves(place)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn git_is_asked_more_often_than_the_forge_and_at_once_after_work() {
        let live = Live { asked: 100_000, asked_pulls: 100_000, ..Live::default() };
        assert_eq!(due(&live, 100_000), (false, false));
        assert_eq!(due(&live, 100_000 + AGAIN - 1), (false, false));
        assert_eq!(due(&live, 100_000 + AGAIN), (true, false));
        assert_eq!(due(&live, 100_000 + PULLS_AGAIN), (true, true));
        assert_eq!(due(&Live { stale: true, ..live }, 100_001), (true, false));
    }
}
