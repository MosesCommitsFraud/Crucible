//! The commits of a project, on its page, and what one of them changed.

use crucible_diff::Review;
use crucible_kit::{Look, button, icon_button, pixel_dot, spinner, working};
use crucible_proto::{Blamed, Changes, Failure, Logged, ProjectId, Step};
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, Shape, TextEdit, Tx, canvas_with, col, el, icon, row, spacer, text};
use rune_kit::{Menu, MenuItem, SegmentedControl, TextInput};

use crate::app::App;
use crate::graph::{self, Graph, Shown, live};
use crate::overview;
use crate::project::{Listed, hint};
use crate::reason;

/// How long a commit's id is when it is shown.
const SHORT: usize = 7;
/// How far apart the lanes of the graph are, and how tall a row is.
const LANE: f32 = 12.0;
const ROW: f32 = 54.0;
const DOT: f32 = 8.0;
/// How large the signs in controls and in second lines are.
pub const SIGN: f32 = 14.0;

/// One row of the graph: the lane of its commit, and the lanes that go on above and below it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lanes {
    pub at: usize,
    pub above: Vec<bool>,
    pub below: Vec<bool>,
}

/// Where each commit stands, the newest first. Each lane waits for the next commit of its line. A lane that
/// waited for a commit that already has one ends in its row.
pub fn graph(commits: &[Logged]) -> Vec<Lanes> {
    let mut open: Vec<Option<&str>> = Vec::new();
    commits
        .iter()
        .map(|commit| {
            let above: Vec<bool> = open.iter().map(Option::is_some).collect();
            let id = Some(commit.id.as_str());
            let at = match open
                .iter()
                .position(|it| *it == id)
                .or_else(|| open.iter().position(Option::is_none))
            {
                Some(at) => at,
                None => {
                    open.push(None);
                    open.len() - 1
                }
            };
            for lane in open.iter_mut().filter(|it| **it == id) {
                *lane = None;
            }
            let mut parents = commit.parents.iter().map(String::as_str);
            open[at] = parents.next();
            for parent in parents.filter(|it| !open.contains(&Some(*it))).collect::<Vec<_>>() {
                match open.iter().position(Option::is_none) {
                    Some(free) => open[free] = Some(parent),
                    None => open.push(Some(parent)),
                }
            }
            while open.last() == Some(&None) {
                open.pop();
            }
            Lanes { at, above, below: open.iter().map(Option::is_some).collect() }
        })
        .collect()
}

fn dot(color: Color) -> El {
    let dot = pixel_dot([DOT / 2.0, DOT / 2.0], DOT / 2.0);
    canvas_with(move |_, _| Shape::new().fill_path(&dot, color)).size(DOT, DOT)
}

/// The lanes of one row, each as a line from the top, a dot or a piece of line in the middle, and a line to the
/// bottom.
/// `wide` is the most lanes of any row, so that all titles start in one column.
fn lanes(lanes: &Lanes, wide: usize, look: &Look) -> El {
    let theme = &look.theme;
    let line =
        |on: bool, tall: f32| el().w(2.0).h(tall).fill(if on { theme.muted } else { Color::TRANSPARENT });
    let half = (ROW - DOT) / 2.0;
    let each = (0..wide).map(|lane| {
        let (above, below) = (lanes.above.get(lane) == Some(&true), lanes.below.get(lane) == Some(&true));
        let middle = if lane == lanes.at { dot(theme.accent) } else { line(above || below, DOT) };
        col().w(LANE).h(ROW).center().child(line(above, half)).child(middle).child(line(below, half))
    });
    row().key("graph").h(ROW).a11y_hidden().children(each)
}

/// What is known of the history of the project in sight.
#[derive(Default)]
pub struct History {
    of: Option<ProjectId>,
    pub known: Option<Result<Vec<Logged>, Failure>>,
    asking: bool,
    /// The commit on a page of its own, and what it changed.
    pub viewing: Option<String>,
    pub files: Review,
    pub failed: Option<Failure>,
    /// Words that the title, the author, the id or a branch must contain.
    pub search: TextEdit,
    /// Only the commits that changed this file.
    pub file: Option<String>,
    /// The commit that the one on its page is compared to, instead of the one before it.
    pub since: Option<String>,
    /// The list to choose it from.
    pub choosing: rune_kit::MenuState,
    /// Which commit last changed each line of `file`, shown instead of the commits, and whether it goes on.
    pub blaming: bool,
    pub blame: Option<Result<(Vec<Blamed>, bool), Failure>>,
    /// The steps of the branch that can be undone, and the list of them.
    pub steps: Option<Result<Vec<Step>, Failure>>,
    pub undoing: rune_kit::MenuState,
    /// All branches, where they are shown instead of this one.
    pub graph: Graph,
}

/// Whether the commit is one of those sought. Every word must be found somewhere, whatever the case.
pub fn sought(commit: &Logged, search: &str) -> bool {
    let all =
        format!("{} {} {} {}", commit.title, commit.author, commit.id, commit.refs.join(" ")).to_lowercase();
    search.to_lowercase().split_whitespace().all(|word| all.contains(word))
}

const FILES: crucible_diff::Access<App> = crucible_diff::Access {
    read: |app| &app.history.files,
    write: |app| &mut app.history.files,
    choose: |_, _| {},
    refresh: |_| {},
    ignore_space: |app, ignore| app.history.files.hide_space(ignore),
    shared: |_| false,
    can_discard: |_| false,
    discard: |_, _, _| {},
    open_file: |_, _, _, _| {},
    send: |_, _| {},
    quote: |_, _, _, _| {},
    can_quote: |_| false,
    thread: false,
    scopes: None,
    file_history: Some(|app, path| app.history_of_file(Some(path.to_owned()))),
    start: None,
    can_comment: true,
    piece: None,
    talk: None,
    ticked: None,
    typed: None,
    above: None,
    fetch: None,
};

impl History {
    /// Nothing is known of the project yet.
    pub fn of(project: Option<ProjectId>, shown: Shown) -> Self {
        Self { of: project, graph: Graph { shown, ..Graph::default() }, ..Self::default() }
    }
}

impl App {
    /// Asks for the history if it is in sight. What is known of another project is gone then.
    pub fn look_at_history(&mut self) {
        let project = self.project();
        if self.listed != Some(Listed::History) || self.open.is_some() {
            return;
        }
        if self.history.of != project {
            let search = std::mem::take(&mut self.history.search);
            self.history = History { search, ..History::of(project, self.history.graph.shown) };
        }
        self.look_at_graph();
        if let (Some(project), Some(link)) = (project, &self.link)
            && !self.history.asking
        {
            self.history.asking = true;
            link.history(project, self.history.file.clone());
            link.steps(project);
        }
    }

    /// Who wrote what may be different too.
    fn look_at_history_again(&mut self) {
        self.look_at_history();
        self.history.blame = None;
        self.blame_file(self.history.blaming);
    }

    pub fn history_project(&self) -> Option<ProjectId> {
        self.history.of
    }

    /// The lines of the file with their commits, or the commits again.
    fn blame_file(&mut self, on: bool) {
        self.history.blaming = on;
        let (Some(project), Some(file), Some(link)) =
            (self.history.of, self.history.file.clone(), &self.link)
        else {
            return;
        };
        if on && self.history.blame.is_none() {
            link.blame(project, file);
        }
    }

    pub fn blame_known(
        &mut self,
        project: ProjectId,
        file: &str,
        found: Result<(Vec<Blamed>, bool), Failure>,
    ) {
        if self.history.of == Some(project) && self.history.file.as_deref() == Some(file) {
            self.history.blame = Some(found);
        }
    }

    pub fn steps_known(&mut self, project: ProjectId, found: Result<Vec<Step>, Failure>) {
        if self.history.of == Some(project) {
            self.history.steps = Some(found);
        }
    }

    /// Undoes the steps from the newest to this one.
    fn undo_steps(&mut self, to: String) {
        self.history.undoing = rune_kit::MenuState::default();
        if let (Some(project), Some(link)) = (self.history.of, &self.link) {
            link.go_back(project, to);
        }
    }

    /// Everything that is shown of the branch is different now.
    pub fn went_back(&mut self, project: ProjectId, done: Result<(), Failure>) {
        if let Err(failure) = done {
            self.problem = Some(failure);
        }
        if self.history.of == Some(project) {
            (self.history.asking, self.history.viewing) = (false, None);
            self.history.graph.asking = false;
            self.look_at_history_again();
        }
        self.look_at_sync();
    }

    pub fn history_known(
        &mut self,
        project: ProjectId,
        file: Option<&str>,
        found: Result<Vec<Logged>, Failure>,
    ) {
        // An answer for another file, or for all of them, came late.
        if self.history.of == Some(project) && self.history.file.as_deref() == file {
            self.history.asking = false;
            self.history.known = Some(found);
        }
    }

    /// The commits that changed one file, or all of them again, in the list.
    pub fn history_of_file(&mut self, file: Option<String>) {
        if self.history.file == file {
            self.history.viewing = None;
            return;
        }
        (self.history.file, self.history.known, self.history.viewing) = (file, None, None);
        (self.history.blaming, self.history.blame) = (false, None);
        self.history.asking = false;
        self.look_at_history();
    }

    /// Shows a commit on the page with the history, from wherever the graph is.
    pub fn visit_commit(&mut self, id: String) {
        if self.board.is_some() {
            self.new_thread(self.history.of);
            self.list_on_page(Listed::History);
        }
        self.view_commit(id);
    }

    pub fn view_commit(&mut self, id: String) {
        self.history.since = None;
        self.compare_commit(id);
    }

    /// What the commit changed since `history.since`, or since the one before it.
    fn compare_commit(&mut self, id: String) {
        let Some(project) = self.history.of else { return };
        self.history.files = self.new_review();
        self.history.files.hide_space(self.settings.hides_space);
        (self.history.failed, self.history.choosing) = (None, rune_kit::MenuState::default());
        if let Some(link) = &self.link {
            link.commit_diff(project, id.clone(), self.history.since.clone());
        }
        self.history.viewing = Some(id);
    }

    fn compare_to(&mut self, since: Option<String>) {
        let Some(id) = self.history.viewing.clone() else { return };
        self.history.since = since.filter(|it| *it != id);
        self.compare_commit(id);
    }

    fn leave_commit(&mut self) {
        self.history.viewing = None;
    }

    pub fn commit_diff_known(
        &mut self,
        project: ProjectId,
        id: &str,
        since: Option<&str>,
        found: Result<Changes, Failure>,
    ) {
        let asked = self.history.viewing.as_deref() == Some(id) && self.history.since.as_deref() == since;
        if self.history.of != Some(project) || !asked {
            return;
        }
        match found {
            Ok(changes) => self.history.files.show(Some(changes)),
            Err(failure) => self.history.failed = Some(failure),
        }
    }
}

pub fn list(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let again =
        icon_button(look, &icons::REFRESH, texts.look_again).key("again").on_press(|app: &mut App| {
            (app.history.asking, app.history.graph.asking) = (false, false);
            app.look_at_history_again();
        });
    let field = TextInput::new(&app.history.search)
        .plain()
        .text_style(font::UI)
        .label(texts.search_history)
        .placeholder(texts.search_history)
        .width(None)
        .on_edit(|app: &mut App| &mut app.history.search)
        .build(&look.theme.kit)
        .key("search-field");
    let search = crucible_kit::well(look)
        .key("search")
        .h(28.0)
        .pl(9.0)
        .grow(1.0)
        .flex_basis(140.0)
        .min_w(0.0)
        .child(crucible_kit::glass(look))
        .child(row().key("text").ml(-3.0).grow(1.0).min_w(0.0).child(field));
    // One file has no branches.
    let shown = app.history.graph.shown;
    let all = shown != Shown::This && app.history.file.is_none();
    let at = Shown::ALL.iter().position(|it| *it == shown);
    let which = app.history.file.is_none().then(|| {
        SegmentedControl::new(&[texts.this_branch, texts.all_branches, texts.live], at)
            .key("which")
            .label(texts.history)
            .fit()
            .look(look.theme.segmented())
            .on_pick(|app: &mut App, at, _| app.show_graph(Shown::ALL[at]))
            .build(&look.theme.kit)
    });
    // What is live is asked for again and again, and says so by itself.
    let asking = match shown {
        Shown::Live if all => app.history.graph.known.is_none() && app.history.graph.asking,
        _ if all => app.history.graph.asking,
        _ => app.history.asking,
    };
    let controls = row()
        .key("controls")
        .w_full()
        .mb(8.0)
        .px(10.0)
        .py(4.0)
        .gap(8.0)
        .center_y()
        // Without room for all of it in one line, it takes two.
        .flex_wrap()
        .child(search)
        .children(asking.then(|| spinner(look, SIGN, look.theme.muted)))
        .children(which)
        .child(undo(app, look, layer))
        .child(again);
    // The file the list is limited to, with the way back to all commits.
    let file = app.history.file.as_ref().map(|path| {
        let whole = button(look, texts.whole_history, false, true, |app: &mut App| app.history_of_file(None))
            .key("whole");
        let blaming = app.history.blaming;
        let switch = if blaming { texts.commits } else { texts.who_wrote_what };
        let switch =
            button(look, switch, false, true, move |app: &mut App| app.blame_file(!blaming)).key("blame");
        row()
            .key("file")
            .w_full()
            .px(10.0)
            .py(4.0)
            .gap(8.0)
            .center_y()
            .child(icon(&icons::HISTORY, SIGN).color(look.theme.muted).a11y_hidden())
            .child(text(path.clone()).key("path").font(font::CODE).color(look.theme.text).truncate().shrink())
            .child(spacer())
            .child(switch)
            .child(whole)
    });
    if app.history.blaming && app.history.file.is_some() {
        let rows = match &app.history.blame {
            None => vec![working(look, look.theme.muted)],
            Some(Err(failure)) => vec![hint(&reason::said(failure, texts), look)],
            Some(Ok((chunks, cut))) => {
                let each = chunks.iter().map(|it| chunk(app, it, look));
                each.chain(cut.then(|| hint(texts.blame_cut, look))).collect()
            }
        };
        return col()
            .key("history")
            .w_full()
            .child(controls)
            .children(file)
            .child(col().key("blame").w_full().children(rows));
    }
    let rows = match &app.history.known {
        _ if all && shown == Shown::Live && app.history.search.text.trim().is_empty() => {
            live::list(app, look)
        }
        _ if all => graph::list(app, look),
        None => Vec::new(),
        Some(Err(failure)) => vec![hint(&reason::said(failure, texts), look)],
        Some(Ok(all)) if all.is_empty() => vec![hint(texts.no_history, look)],
        Some(Ok(all)) => {
            let search = app.history.search.text.trim();
            // Lines only join up in the whole list, and the history of a file leaves commits out.
            let whole = search.is_empty() && app.history.file.is_none();
            let graph = if whole { graph(all) } else { Vec::new() };
            let wide =
                graph.iter().map(|it| it.above.len().max(it.below.len()).max(it.at + 1)).max().unwrap_or(1);
            let found: Vec<El> = all
                .iter()
                .enumerate()
                .filter(|(_, it)| sought(it, search))
                .map(|(at, it)| line(app, it, graph.get(at).map(|lanes| (lanes, wide)), look))
                .collect();
            if found.is_empty() { vec![hint(texts.nothing_found, look)] } else { found }
        }
    };
    col().key("history").w_full().child(controls).children(file).children(rows)
}

/// Lines that one commit last changed, beside the commit, which opens on its page.
fn chunk(app: &App, chunk: &Blamed, look: &Look) -> El {
    let theme = &look.theme;
    let id = chunk.commit.clone();
    let when = overview::ago(chunk.at, app.now, look.texts);
    let about = col()
        .key("commit")
        .w(220.0)
        .px(10.0)
        .py(4.0)
        .gap(2.0)
        .radius(size::CONTROL_RADIUS)
        .hover_fill(theme.calm.rest)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(chunk.title.clone())
        .focusable(true)
        .on_press(move |app: &mut App| app.view_commit(id.clone()))
        .child(text(chunk.title.clone()).key("title").font(font::SMALL).color(theme.text).truncate())
        .child(
            text(format!("{} · {} · {when}", short(&chunk.commit), chunk.author))
                .key("about")
                .font(font::SMALL)
                .color(theme.muted)
                .truncate(),
        );
    let lines = chunk.lines.iter().enumerate().map(|(at, line)| {
        row()
            .gap(10.0)
            .child(
                text((chunk.first + at).to_string())
                    .font(font::CODE)
                    .color(theme.muted)
                    .w(40.0)
                    .a11y_hidden(),
            )
            .child(text(line.clone()).font(font::CODE).color(theme.text).truncate().shrink())
    });
    row()
        .key(format!("chunk-{}", chunk.first))
        .w_full()
        .py(2.0)
        .gap(8.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], theme.line)
        .child(about)
        .child(col().grow(1.0).min_w(0.0).py(4.0).children(lines))
}

/// The steps of the branch, the newest first. Choosing one undoes it and all newer ones.
fn undo(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let steps = app.history.steps.as_ref().and_then(|it| it.as_ref().ok()).map_or(&[][..], Vec::as_slice);
    let trigger = row()
        .h(size::ROW)
        .px(8.0)
        .gap(4.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover_fill(theme.calm.rest)
        .cursor(Cursor::Pointer)
        .child(icon(&icons::ARROW_BACK_UP, SIGN).color(theme.muted).a11y_hidden())
        .child(text(texts.undo_steps).font(font::UI).color(theme.text))
        .child(icon(&icons::CHEVRON_DOWN, SIGN).color(theme.muted).a11y_hidden());
    let menu = Menu::new("undo")
        .label(texts.undo_steps)
        .trigger(trigger)
        .open_state(&app.history.undoing, |app: &mut App| &mut app.history.undoing);
    if steps.is_empty() {
        return menu
            .item(MenuItem::new(texts.no_steps).key("none").aria_disabled(true))
            .build(&theme.kit, layer);
    }
    let each = steps.iter().enumerate().map(|(at, it)| {
        let before = it.before.clone();
        let when = overview::ago(it.at, app.now, look.texts);
        MenuItem::new(it.what.clone())
            .key(format!("step-{at}"))
            .description(when)
            .a11y_description(texts.undo_hint)
            .on_select(move |app: &mut App| app.undo_steps(before.clone()))
    });
    each.fold(menu, Menu::item).build(&theme.kit, layer)
}

/// What the commit is compared to, with a list of the others to choose from.
fn compared(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let all = app.history.known.as_ref().and_then(|it| it.as_ref().ok()).map_or(&[][..], Vec::as_slice);
    let since = app.history.since.as_deref();
    let chosen = since.and_then(|id| all.iter().find(|it| it.id == id));
    let name = chosen
        .map_or_else(|| texts.the_one_before.to_owned(), |it| format!("{} · {}", short(&it.id), it.title));
    let trigger = row()
        .h(size::ROW)
        .px(8.0)
        .gap(4.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover_fill(theme.calm.rest)
        .cursor(Cursor::Pointer)
        .child(text(name).key("since").font(font::UI).color(theme.text).truncate().shrink())
        .child(icon(&icons::CHEVRON_DOWN, SIGN).color(theme.muted).a11y_hidden());
    let viewing = app.history.viewing.clone();
    let menu = Menu::new("compare")
        .label(texts.compared_to)
        .trigger(trigger)
        .open_state(&app.history.choosing, |app: &mut App| &mut app.history.choosing);
    let before = MenuItem::new(texts.the_one_before)
        .key("before")
        .selected(since.is_none())
        .on_select(|app: &mut App| app.compare_to(None));
    let others = all.iter().filter(|it| Some(&it.id) != viewing.as_ref()).enumerate().map(|(at, it)| {
        let id = it.id.clone();
        MenuItem::new(it.title.clone())
            .key(format!("since-{at}"))
            .description(short(&it.id).to_owned())
            .selected(since == Some(it.id.as_str()))
            .on_select(move |app: &mut App| app.compare_to(Some(id.clone())))
    });
    let menu = others.fold(menu.item(before), Menu::item);
    row()
        .key("compared")
        .w_full()
        .gap(6.0)
        .center_y()
        .child(text(texts.compared_to).font(font::SMALL).color(theme.muted))
        .child(menu.build(&theme.kit, layer).shrink())
}

pub fn short(id: &str) -> &str {
    id.get(..SHORT).unwrap_or(id)
}

/// The branches and tags at a commit, each as a small pill, with the colour of the line it is on, if there is one.
pub fn refs(commit: &Logged, ink: Option<Color>, look: &Look) -> impl Iterator<Item = El> {
    let theme = &look.theme;
    let ink = ink.unwrap_or(theme.muted);
    commit.refs.iter().enumerate().map(move |(at, name)| {
        let sign = if commit.tags.contains(name) { &icons::TAG } else { &icons::GIT_BRANCH };
        row()
            .key(format!("ref-{at}"))
            .h(20.0)
            .px(6.0)
            .gap(4.0)
            .center_y()
            .radius(size::SMALL_ROW_RADIUS)
            .fill(theme.calm.rest)
            .child(icon(sign, 12.0).color(ink).a11y_hidden())
            .child(text(name.clone()).font(font::SMALL).color(ink).truncate())
            .max_w(160.0)
    })
}

fn line(app: &App, commit: &Logged, graph: Option<(&Lanes, usize)>, look: &Look) -> El {
    let theme = &look.theme;
    let small = |it: String| text(it).font(font::SMALL).color(theme.muted);
    let about = format!("{} · {}", short(&commit.id), commit.author);
    let words = col()
        .key("words")
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
        .child(text(commit.title.clone()).key("title").font(font::UI).color(theme.text).truncate())
        .child(small(about).key("about").truncate());
    let id = commit.id.clone();
    row()
        .key(format!("commit-{}", short(&commit.id)))
        .w_full()
        .h(ROW)
        .px(10.0)
        .gap(10.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover_fill(theme.calm.rest)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(commit.title.clone())
        .focusable(true)
        .on_press(move |app: &mut App| app.view_commit(id.clone()))
        .child(match graph {
            Some((graph, wide)) => lanes(graph, wide, look),
            None => icon(&icons::GIT_COMMIT, size::ICON).color(theme.muted).a11y_hidden(),
        })
        .child(words)
        .children(refs(commit, None, look))
        .child(small(overview::ago(commit.at, app.now, look.texts)).key("when"))
}

/// The list goes back only so far, but the lines of a file name every commit.
fn found(history: &History, id: &str) -> Option<Logged> {
    let graph = history.graph.known.iter().flatten().flat_map(|it| &it.commits);
    let listed = history.known.iter().flatten().flatten().chain(graph).find(|it| it.id == id).cloned();
    listed.or_else(|| {
        let (chunks, _) = history.blame.as_ref()?.as_ref().ok()?;
        let it = chunks.iter().find(|it| it.commit == id)?;
        let (title, author) = (it.title.clone(), it.author.clone());
        Some(Logged {
            id: id.to_owned(),
            title,
            author,
            at: it.at,
            refs: Vec::new(),
            tags: Vec::new(),
            parents: Vec::new(),
        })
    })
}

/// The page of a commit, with what it changed.
pub fn page(app: &App, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    let id = app
        .history
        .viewing
        .as_deref()
        .filter(|_| app.open.is_none() && app.listed == Some(Listed::History))?;
    let commit = &found(&app.history, id)?;
    let (theme, texts) = (&look.theme, look.texts);
    let back = row()
        .key("back")
        .h(size::ROW)
        .px(8.0)
        .gap(6.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover_fill(theme.calm.rest)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{}: {}", texts.back, texts.history))
        .focusable(true)
        .child(icon(&icons::ARROW_LEFT, SIGN).color(theme.muted).a11y_hidden())
        .child(text(texts.history).font(font::UI).color(theme.muted))
        .on_press(App::leave_commit);
    let title = row()
        .key("title")
        .w_full()
        .gap(10.0)
        .center_y()
        .child(text(commit.title.clone()).key("name").font(font::QUESTION).color(theme.text).shrink())
        .child(text(short(&commit.id).to_owned()).key("id").font(font::CODE).color(theme.muted));
    let (whole, id) = (commit.id.clone(), commit.id.clone());
    let copy = icon_button(look, &icons::COPY, texts.copy_id)
        .key("copy")
        .on_press(move |_: &mut App, tx: &mut Tx| tx.copy(whole.clone()));
    let (added, removed) = app.history.files.totals().unwrap_or_default();
    let mut about = vec![commit.author.clone()];
    about.push(overview::ago(commit.at, app.now, texts));
    let meta = row()
        .key("meta")
        .w_full()
        .gap(10.0)
        .center_y()
        .flex_wrap()
        .child(text(about.join(" · ")).key("about").font(font::SMALL).color(theme.muted))
        .children(refs(commit, None, look))
        .children(
            app.history
                .files
                .totals()
                .map(|_| text(format!("+{added}")).key("added").font(font::SMALL_MEDIUM).color(theme.added)),
        )
        .children(app.history.files.totals().map(|_| {
            text(format!("−{removed}")).key("removed").font(font::SMALL_MEDIUM).color(theme.removed)
        }))
        .child(spacer())
        .child(
            button(look, texts.stand_files, false, true, move |app: &mut App| app.view_stand(id.clone()))
                .key("files"),
        )
        .child(copy);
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
        .child(compared(app, look, layer));
    let body = match (&app.history.failed, app.history.files.totals()) {
        (Some(failure), _) => {
            col().key("failed").px(24.0).child(hint(&reason::said(failure, texts), look).px(0.0))
        }
        (None, None) => row().key("waiting").px(24.0).py(24.0).child(working(look, theme.muted)),
        (None, Some(_)) => {
            let changes = crucible_diff::review(app, look, FILES, layer).grow(1.0).min_h(0.0);
            col().key("files").w_full().grow(1.0).min_h(0.0).child(changes)
        }
    };
    Some(
        col()
            .key("commit-page")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .child(head)
            .child(row().key("rule").w_full().h(1.0).fill(theme.line))
            .child(body.key("body")),
    )
}
