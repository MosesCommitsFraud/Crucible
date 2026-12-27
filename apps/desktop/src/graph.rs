//! All branches of the project in sight, with their commits, their pull requests and the threads that work on them.
//! It is shown on the page with the history, instead of the commits of one branch.

use std::collections::HashMap;

use crucible_kit::Look;
use crucible_proto::{
    Branched, Failure, Logged, ProjectId, Pull, PullQuery, PullState, Thread, ThreadId, ThreadState,
};
use crucible_theme::{font, size};
use rune::{Cursor, El, col, icon, row, text};

use crate::app::App;
use crate::history::{self, SIGN};
use crate::link::{PullsAsked, PullsFound};
use crate::overview;
use crate::project::hint;
use crate::pull;
use crate::reason;

pub mod draw;
pub mod layout;
pub mod live;

use draw::{Doing, Node};
use layout::{Gone, Layout, Stand};

/// How many commits are asked for, and how many pull requests that wait.
pub const MOST: u16 = 200;
const PULLS: u16 = 100;
/// About as many that ended as there are commits, one less than two pages of GitHub. They are asked for once, and
/// after that only what ended last.
const ENDED: u16 = 199;
const LAST: u16 = 50;
/// More branches beside each other nobody can follow.
const LANES: usize = 8;

/// What the page with the history shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shown {
    /// The commits of the branch that is checked out.
    This,
    /// Those of all branches.
    #[default]
    All,
    /// What goes on right now, and what came last.
    Live,
}

impl Shown {
    pub const ALL: [Self; 3] = [Self::This, Self::All, Self::Live];
}

/// What the daemon said.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub commits: Vec<Logged>,
    pub more: bool,
    pub branches: Vec<Branched>,
}

#[derive(Default)]
pub struct Graph {
    pub shown: Shown,
    pub known: Option<Result<Found, Failure>>,
    pub asking: bool,
    /// Those of the project, whoever asked for them.
    pub pulls: Vec<Pull>,
    pub live: live::Live,
}

/// A branch with all that is known of it here.
pub struct Standing<'a> {
    pub branch: &'a Branched,
    pub pull: Option<&'a Pull>,
    pub threads: Vec<&'a Thread>,
    /// The commit of the usual branch that brought it in as one.
    pub squashed: Option<&'a str>,
}

impl Standing<'_> {
    /// Its pull request ended, and nobody works on it any more.
    fn is_over(&self) -> bool {
        let ended = self.pull.is_some_and(|it| matches!(it.state, PullState::Merged | PullState::Closed));
        ended && !self.branch.here && self.threads.is_empty()
    }
}

/// A pull request that came in as one commit, and whose branch is gone.
pub struct Landed<'a> {
    pub pull: &'a Pull,
    pub way: Gone,
}

/// What Git has forgotten: branches that were squashed and deleted. The forge knows where they began.
pub fn landed<'a>(commits: &[Logged], pulls: &'a [Pull], all: &[Standing]) -> Vec<Landed<'a>> {
    let at: HashMap<&str, usize> = commits.iter().enumerate().map(|(at, it)| (it.id.as_str(), at)).collect();
    let before: Vec<Option<usize>> =
        commits.iter().map(|it| at.get(it.parents.first()?.as_str()).copied()).collect();
    // Forges put the number behind the title.
    let number = |it: &Logged| it.title.strip_suffix(')')?.rsplit_once("(#")?.1.parse::<u64>().ok();
    let named: HashMap<u64, usize> =
        commits.iter().enumerate().filter_map(|(at, it)| Some((number(it)?, at))).collect();
    // Those that are still here have a line with their commits.
    let drawn: Vec<&str> = all
        .iter()
        .filter(|it| at.contains_key(it.branch.tip.as_str()))
        .filter_map(|it| it.squashed)
        .collect();
    let oldest = commits.iter().map(|it| it.at).min().unwrap_or_default();
    let of = |pull: &'a Pull| {
        let known = pull.landed.as_deref().and_then(|it| at.get(it).copied());
        let into = known.or_else(|| named.get(&pull.number).copied())?;
        // Git knows the way of a real merge itself.
        if commits[into].parents.len() != 1 || drawn.contains(&commits[into].id.as_str()) {
            return None;
        }
        let earlier = || std::iter::successors(before[into], |it| before[*it]);
        let began = pull.began.as_deref();
        let from = earlier().find(|it| began == Some(commits[*it].id.as_str()));
        // One that began at another branch, or nobody knows where, was there at the latest when it was opened.
        let opened = || earlier().find(|it| commits[*it].at <= pull.created);
        let from = from.or_else(|| if pull.created < oldest { None } else { opened().or(before[into]) });
        Some(Landed { pull, way: Gone { into, from } })
    };
    let mut found: Vec<_> = pulls.iter().filter(|it| it.state == PullState::Merged).filter_map(of).collect();
    found.sort_by_key(|it| (it.way.into, it.pull.number));
    found.dedup_by_key(|it| it.way.into);
    found
}

/// The name of a branch without that of the server it is on.
fn own_name(branch: &Branched) -> &str {
    let without = || branch.name.split_once('/').map(|it| it.1);
    branch.server.then(without).flatten().unwrap_or(&branch.name)
}

impl App {
    /// Asks for the branches if they are in sight.
    pub fn look_at_graph(&mut self) {
        let shown = self.graph_shown();
        if shown == Shown::This || self.history.file.is_some() || self.history.graph.asking {
            return;
        }
        self.ask_for_graph();
        self.ask_for_graph_pulls();
    }

    /// The page of the pull requests always shows what is live.
    fn graph_shown(&self) -> Shown {
        if self.sees_pull_graph() { Shown::Live } else { self.history.graph.shown }
    }

    fn ask_for_graph(&mut self) {
        let now = (self.clock)();
        let (Some(project), Some(link)) = (self.history_project(), &self.link) else { return };
        link.graph(project, false);
        let graph = &mut self.history.graph;
        graph.asking = true;
        (graph.live.asked, graph.live.stale) = (now, false);
    }

    fn ask_for_graph_pulls(&mut self) {
        let now = (self.clock)();
        let (Some(project), Some(link)) = (self.history_project(), &self.link) else { return };
        let live = &mut self.history.graph.live;
        // Never the same question twice at once.
        if !live.awaited.is_empty() {
            return;
        }
        let ended = |most| PullsAsked { query: PullQuery { began: true, ..PullQuery::ended() }, most };
        let open = PullsAsked { query: PullQuery::open(), most: PULLS };
        // What ended last comes sooner than all of them.
        let whole = (!live.whole).then(|| ended(ENDED));
        for asked in [open, ended(LAST)].into_iter().chain(whole) {
            live.awaited.push(asked.clone());
            link.pulls(project, asked);
        }
        live.asked_pulls = now;
    }

    pub fn show_graph(&mut self, shown: Shown) {
        self.history.graph.shown = shown;
        self.look_at_graph();
    }

    /// The branches come first without their lines, since counting those takes longer.
    pub fn graph_known(&mut self, project: ProjectId, lines: bool, found: Result<Found, Failure>) {
        if self.history_project() != Some(project) {
            return;
        }
        // What is live is asked for often, and does not show what takes longer.
        let live = self.graph_shown() == Shown::Live;
        let graph = &mut self.history.graph;
        graph.asking = !lines && found.is_ok() && !live;
        match found {
            Ok(mut found) => {
                if !lines {
                    let before = graph.known.iter().flatten().flat_map(|it| &it.branches);
                    let before: Vec<_> = before.filter(|it| it.added.is_some()).collect();
                    for it in &mut found.branches {
                        if let Some(old) = before.iter().find(|old| old.tip == it.tip && old.base == it.base)
                        {
                            (it.added, it.removed) = (old.added, old.removed);
                        }
                    }
                }
                graph.known = Some(Ok(found));
            }
            // What is shown already stays.
            Err(failure) if matches!(graph.known, Some(Ok(_))) => {
                // Whoever asks again and again by itself does not complain each time.
                if !lines && !live {
                    self.problem = Some(failure);
                }
            }
            Err(failure) => graph.known = Some(Err(failure)),
        }
        if let Some(link) = self.link.as_ref().filter(|_| self.history.graph.asking) {
            link.graph(project, true);
        }
    }

    /// Whoever asked for them.
    pub fn graph_pulls_known(
        &mut self,
        project: ProjectId,
        asked: &PullsAsked,
        found: &Result<PullsFound, Failure>,
    ) {
        if self.history_project() != Some(project) {
            return;
        }
        let live = &mut self.history.graph.live;
        live.awaited.retain(|it| it != asked);
        live.whole |= found.is_ok() && asked.query.began && asked.most == ENDED;
        let Ok(found) = found else { return };
        let pulls = &mut self.history.graph.pulls;
        for new in &found.pulls {
            let mut new = new.clone();
            if let Some(at) = pulls.iter().position(|it| it.number == new.number) {
                // Most lists do not say where a branch began, and that does not change.
                let old = pulls.swap_remove(at);
                new.began = new.began.or(old.began);
                new.landed = new.landed.or(old.landed);
                if asked.query.began {
                    new.checks = old.checks;
                }
            }
            pulls.push(new);
        }
        self.live_pulls_known();
    }

    /// The branches with what belongs to them. What goes on comes before what is over.
    pub fn standings<'a>(&'a self, found: &'a Found) -> Vec<Standing<'a>> {
        let project = self.history_project();
        let mut all: Vec<_> = found
            .branches
            .iter()
            .map(|branch| {
                let name = own_name(branch);
                let of = |it: &&Pull| !branch.usual && it.branch == name && it.base != name;
                // One that waits says more than one that ended.
                let rank = |it: &&Pull| (matches!(it.state, PullState::Open | PullState::Draft), it.updated);
                let pull = self.history.graph.pulls.iter().filter(of).max_by_key(rank);
                let works = |it: &&Thread| {
                    it.project == project
                        && it.state == ThreadState::Active
                        && it.branch.as_deref() == Some(name)
                };
                let mut threads: Vec<_> = self.state.threads.values().filter(works).collect();
                threads.sort_by_key(|it| std::cmp::Reverse(it.updated));
                let merged = pull.filter(|it| it.state == PullState::Merged && branch.ahead != Some(0));
                let squashed = merged.and_then(|it| {
                    // Forges put the number behind the title.
                    let ends = format!("(#{})", it.number);
                    found.commits.iter().find(|it| it.title.ends_with(&ends)).map(|it| it.id.as_str())
                });
                Standing { branch, pull, threads, squashed }
            })
            .collect();
        all.sort_by_key(|it| (!it.branch.usual, !it.branch.here, it.is_over()));
        all
    }
}

/// The commits of all branches with the lines between them.
pub fn list(app: &App, look: &Look) -> Vec<El> {
    let texts = look.texts;
    let found = match &app.history.graph.known {
        None => return Vec::new(),
        Some(Err(failure)) => return vec![hint(&reason::said(failure, texts), look)],
        Some(Ok(found)) if found.commits.is_empty() => return vec![hint(texts.no_history, look)],
        Some(Ok(found)) => found,
    };
    let all = app.standings(found);
    let mut tips: HashMap<&str, Vec<&Standing>> = HashMap::new();
    for it in &all {
        tips.entry(&it.branch.tip).or_default().push(it);
    }
    let of = |it: &Logged| tips.get(it.id.as_str()).map_or(&[][..], Vec::as_slice);
    let search = app.history.search.text.trim();
    if !search.is_empty() {
        // Lines only join up in the whole list.
        let some = found.commits.iter().filter(|it| history::sought(it, search));
        let some: Vec<El> = some.map(|it| line(app, it, of(it), None, None, look)).collect();
        return if some.is_empty() { vec![hint(texts.nothing_found, look)] } else { some };
    }
    let stands: Vec<_> = all
        .iter()
        .map(|it| Stand {
            tip: &it.branch.tip,
            usual: it.branch.usual,
            hidden: it.is_over() && it.squashed.is_none() && it.branch.ahead != Some(0),
            squashed: it.squashed,
            on: false,
        })
        .collect();
    let landed = landed(&found.commits, &app.history.graph.pulls, &all);
    let gone: Vec<Gone> = landed.iter().map(|it| it.way).collect();
    let layout = Layout::new(&found.commits, &stands, &gone, LANES);
    let rows = layout.rows.iter().zip(&layout.dots).zip(layout.pieces()).map(|((at, dot), pieces)| {
        let commit = &found.commits[*at];
        let node = if of(commit).iter().any(|it| it.branch.here) {
            Node::Here
        } else if commit.parents.len() > 1 {
            Node::Merge
        } else {
            Node::Commit
        };
        let graph = draw::row(pieces, *dot, node, &layout, look);
        let came = landed.iter().position(|it| it.way.into == *at);
        let came = came.map(|at| (landed[at].pull, layout.sides[at].map(|it| draw::ink(it.tone, look))));
        line(app, commit, of(commit), Some((graph, layout.lines[dot.line].tone)), came, look)
    });
    let left_out = layout.left_out.len() + stands.iter().filter(|it| it.hidden).count();
    let left_out = (left_out > 0).then(|| hint(&(texts.branches_left_out)(left_out), look));
    rows.chain(left_out).collect()
}

/// `came` is the pull request that the commit brought in, with the colour of its way.
fn line(
    app: &App,
    commit: &Logged,
    tips: &[&Standing],
    graph: Option<(El, usize)>,
    came: Option<(&Pull, Option<rune::Color>)>,
    look: &Look,
) -> El {
    let theme = &look.theme;
    let small = |it: String| text(it).font(font::SMALL).color(theme.muted);
    let ink = graph.as_ref().filter(|_| !tips.is_empty()).map(|it| draw::ink(it.1, look));
    let first = row()
        .key("first")
        .w_full()
        .gap(6.0)
        .center_y()
        .children(history::refs(commit, ink, look))
        .child(
            text(commit.title.clone())
                .key("title")
                .font(font::UI)
                .color(theme.text)
                .truncate()
                .grow(1.0)
                .min_w(0.0),
        )
        .child(small(overview::ago(commit.at, app.now, look.texts)).key("when"));
    let about = format!("{} · {}", history::short(&commit.id), commit.author);
    let second = row()
        .key("second")
        .w_full()
        .h(size::TARGET)
        .gap(10.0)
        .center_y()
        .child(small(about).key("about").truncate().shrink())
        .children(came.map(|(pull, ink)| live::pill(&pull.branch, ink.unwrap_or(theme.muted), look)))
        .children(came.zip(app.history_project()).map(|(it, project)| badge(it.0, project, "landed", look)))
        .children(tips.iter().flat_map(|it| stands(app, it, look)));
    let id = commit.id.clone();
    row()
        .key(format!("commit-{}", history::short(&commit.id)))
        .w_full()
        .h(draw::ROW)
        .px(10.0)
        .gap(8.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover_fill(theme.calm.rest)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(commit.title.clone())
        .focusable(true)
        .on_press(move |app: &mut App| app.view_commit(id.clone()))
        .children(graph.map(|it| it.0))
        .child(col().key("words").grow(1.0).min_w(0.0).child(first).child(second))
}

/// Opens a pull request, and says how it stands.
fn badge(pull: &Pull, project: ProjectId, key: &str, look: &Look) -> El {
    let theme = &look.theme;
    let (glyph, color, mark, label) = pull::signs(pull, look);
    let number = pull.number;
    row()
        .key(key.to_owned())
        .h(size::TARGET)
        .gap(4.0)
        .center_y()
        .radius(size::SMALL_RADIUS)
        .hover_fill(theme.calm.held)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(label)
        .focusable(true)
        .on_press(move |app: &mut App| app.go_to_pull(project, number))
        .child(icon(glyph, SIGN).color(color).a11y_hidden())
        .child(text(format!("#{number}")).font(font::even(font::SMALL)).color(theme.muted))
        .children(mark)
}

/// How a branch stands to the usual one, its pull request and the threads that work on it.
fn stands(app: &App, it: &Standing, look: &Look) -> Vec<El> {
    let (theme, texts, branch) = (&look.theme, look.texts, it.branch);
    let small = |said: String, color| text(said).font(font::even(font::SMALL)).color(color);
    let key = |what: &str| format!("{what}-{}", branch.name);
    let mut all = Vec::new();
    if let Some((pull, project)) = it.pull.zip(app.history_project()) {
        all.push(badge(pull, project, &key("pull"), look));
    }
    let ahead = branch.ahead.zip(branch.behind).filter(|it| !branch.usual && *it != (0, 0));
    all.extend(ahead.map(|(ahead, behind)| {
        let said = texts.ahead_and_behind.replacen("{}", &ahead.to_string(), 1);
        let said = said.replacen("{}", &behind.to_string(), 1);
        small(format!("↑{ahead} ↓{behind}"), theme.muted).key(key("ahead")).label(said.clone()).help(said)
    }));
    if let Some((added, removed)) = branch.added.zip(branch.removed).filter(|it| *it != (0, 0)) {
        let lines = row()
            .key(key("lines"))
            .gap(4.0)
            .child(small(format!("+{added}"), theme.added))
            .child(small(format!("−{removed}"), theme.removed));
        all.push(lines);
    }
    all.extend(it.threads.iter().take(2).map(|thread| worker(app, thread, look)));
    all
}

fn worker(app: &App, thread: &Thread, look: &Look) -> El {
    let theme = &look.theme;
    let id: ThreadId = thread.id;
    let doing = if app.state.active_turn(id).is_some() { Doing::Working } else { Doing::Resting };
    row()
        .key(format!("thread-{id}"))
        .h(size::TARGET)
        .gap(4.0)
        .min_w(0.0)
        .max_w(200.0)
        .shrink()
        .center_y()
        .radius(size::SMALL_RADIUS)
        .hover_fill(theme.calm.held)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(thread.title.clone())
        .focusable(true)
        .on_press(move |app: &mut App| app.go_to(id))
        .child(draw::doing(doing, look))
        .child(text(thread.title.clone()).key("title").font(font::SMALL).color(theme.muted).truncate())
}
