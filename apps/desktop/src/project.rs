//! Where a new thread starts: the page of a project, with its threads and its actions below.

use crucible_kit::{Look, button, icon_button};
use crucible_proto::{Project, ProjectId, Thread};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, ScrollSpec, Tx, col, icon, row, spacer, text};
use rune_kit::{Checkbox, Combobox, ComboboxOption};

use crate::app::{App, Connection};
use crate::emblem::emblem;
use crate::others;
use crate::overview::{self, Shelf};
use crate::pulls;
use crate::sidebar::{describe, symbol};

/// Instead of the id of a project.
const FREE: &str = "free";
/// Over the question, so that the field is where the eye rests.
const ABOVE: f32 = 112.0;
/// Below this height the window keeps room for the lists: the question gets smaller and the room above it goes.
pub const LOW: f32 = 640.0;

/// What is listed below the composer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Listed {
    #[default]
    Threads,
    Actions,
    Pulls,
    History,
    Names,
    Releases,
    Issues,
    /// The runs of the workflows of GitHub Actions.
    Runs,
}

/// `dock` is where the first message is written. A `low` window gets a compact head.
pub fn page(app: &App, look: &Look, dock: El, low: bool, layer: &mut Vec<El>) -> El {
    let project = app.project().and_then(|it| app.state.projects.get(&it));
    let (size, below, above) = if low { (font::TITLE, 8.0, 16.0) } else { (font::QUESTION, 20.0, ABOVE) };
    let question = text(look.texts.question).key("question").font(size).color(look.theme.text).wrap();
    let head = col()
        .key("head")
        .w_full()
        .gap(4.0)
        .child(row().w_full().justify_center().pb(below).child(question))
        .children(
            others::missing(app, look.texts)
                .or(missing(app, look).map(str::to_owned))
                .map(|it| text(it).key("missing").font(font::UI).color(look.theme.muted).wrap().px(8.0)),
        );
    let body = col()
        .key("project")
        .w_full()
        .max_w(look.chat)
        .shrink()
        .gap(6.0)
        .child(head)
        .child(dock)
        .children((project.is_some() || app.free).then(|| lists(app, project, look, layer)));
    col()
        .key("main")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(row().w_full().px(size::PAGE_SIDE).pt(above).pb(24.0).justify_center().child(body))
}

fn missing<'a>(app: &'a App, look: &Look) -> Option<&'a str> {
    let texts = look.texts;
    if app.connection != Connection::Connected {
        None
    } else if app.state.projects.is_empty() && !app.free {
        Some(texts.first_project)
    } else if app.project().is_none() && !app.free {
        Some(texts.choose_project)
    } else if app.account().is_none() {
        Some(app.accounts_here().iter().find_map(|it| it.problem.as_deref()).unwrap_or(texts.no_agent))
    } else {
        None
    }
}

/// The name, which also leads to the other projects.
fn name(app: &App, project: Option<&Project>, look: &Look, layer: &mut Vec<El>) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let projects = overview::projects(app).into_iter();
    let mut options: Vec<_> =
        projects.map(|it| ComboboxOption::new(it.id.to_string(), it.name.clone())).collect();
    options.push(ComboboxOption::new(FREE, texts.without_project));
    let chosen = if app.free { Some(FREE.to_owned()) } else { project.map(|it| it.id.to_string()) };
    let name = match project {
        Some(project) => &project.name,
        None if app.free => texts.without_project,
        None => texts.project,
    };
    let trigger = row()
        .h(size::AROUND)
        .px(8.0)
        .gap(7.0)
        .min_w(0.0)
        .shrink()
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover_fill(theme.raised)
        .cursor(Cursor::Pointer)
        .children(project.map(|it| emblem(app, it, look, 14.0)))
        .child(
            text(name.to_owned()).key("name").font(font::SMALL_MEDIUM).color(theme.text).truncate().shrink(),
        );
    Combobox::new("place", &app.places, &options, |app: &mut App| &mut app.places)
        .label(texts.projects)
        .current(chosen.as_deref())
        .search_placeholder(texts.search)
        .empty_message(texts.nothing_found)
        .width(320.0)
        .trigger(trigger)
        .on_choose(|app: &mut App, id, _| {
            let chosen = app.state.projects.keys().copied().find(|it| it.to_string() == id);
            if chosen.is_some() || id == FREE {
                app.choose_project(chosen);
            }
        })
        .build(&theme.kit, layer)
}

/// Where a new thread works: the project and whether it gets a worktree for itself alone, and beside that the branch.
/// Without Git there is only the project's folder.
/// `tight` leaves the words of the worktree and of the branch out, which they then say on hover.
pub fn place(app: &App, look: &Look, tight: bool, layer: &mut Vec<El>) -> (Option<El>, Option<El>) {
    let project = app.project().and_then(|it| app.state.projects.get(&it));
    let line =
        row().key("place-of").min_w(0.0).shrink().gap(2.0).center_y().child(name(app, project, look, layer));
    let (how, branch) = tree(app, look, tight, layer);
    // What the server has, beside the branch it is about.
    let branch = branch.map(|it| {
        row()
            .key("branch-sync")
            .min_w(0.0)
            .shrink()
            .center_y()
            .child(it)
            .children(crate::sync::chip(app, look))
    });
    (Some(line.children(how)), branch)
}

/// The words a new thread's place takes beside the project's name: the worktree and the branch.
pub fn place_words(app: &App, look: &Look) -> f32 {
    let words = |said: &str| rune::text::measure(said, &[], font::SMALL_MEDIUM, None).0.ceil();
    if app.project().is_some() && app.lacks_git() {
        // The sentence may lose its end, which it says on hover; the rest keeps its words.
        return words(look.texts.without_git).min(220.0);
    }
    let Some(found) = app.repository().filter(|_| app.project().is_some()) else { return 0.0 };
    let branch = found.branch.as_deref().map_or(0.0, |it| words(it) + 36.0);
    // What the server has stands beside the branch.
    let sync = if crate::sync::chip(app, look).is_some() { 60.0 } else { 0.0 };
    words(look.texts.own_worktree) + 8.0 + 16.0 + 7.0 + 8.0 + branch + sync
}

fn tree(app: &App, look: &Look, tight: bool, layer: &mut Vec<El>) -> (Option<El>, Option<El>) {
    let (theme, texts) = (&look.theme, look.texts);
    if app.project().is_none() {
        return (None, None);
    }
    if app.origin.is_some() {
        let said = text(texts.earlier_files).font(font::SMALL_MEDIUM).color(theme.text);
        let not = icon_button(look, &icons::X, texts.current_files)
            .key("no-origin")
            .size(size::AROUND, size::AROUND)
            .on_press(|app: &mut App| app.origin = None);
        let line = row().key("origin").min_w(0.0).shrink().px(8.0).gap(6.0).center_y();
        return (Some(line.child(sign(look)).child(said.truncate().shrink()).child(not)), None);
    }
    if app.lacks_git() {
        let said = text(texts.without_git).font(font::SMALL).color(theme.muted);
        return (Some(said.key("without-git").truncate().shrink().help(texts.without_git)), None);
    }
    let Some(found) = app.repository() else { return (None, None) };
    let branch = base(app, look, layer).or_else(|| {
        let name = text(found.branch.clone()?).key("name").font(font::SMALL_MEDIUM).color(theme.muted);
        let help = found.branch.clone()?;
        let branch = row().key("branch").h(size::AROUND).px(8.0).gap(6.0).center_y().min_w(0.0).shrink();
        let branch = branch.child(sign(look));
        Some(if tight { branch.help(help) } else { branch.child(name.truncate().shrink()) })
    });
    let said = text(texts.own_worktree).font(font::SMALL_MEDIUM).color(if app.apart {
        theme.text
    } else {
        theme.muted
    });
    let apart = Checkbox::new(app.apart).label(texts.own_worktree);
    let apart = if tight { apart.hide_label() } else { apart.label_with(|_, _| said).gap(7.0) };
    let apart = apart
        .on_toggle(|app: &mut App| app.apart = !app.apart)
        .build(&theme.kit)
        .min_h(size::TARGET)
        .center_y();
    let apart = row()
        .key("apart")
        .h(size::AROUND)
        .px(8.0)
        .min_w(0.0)
        .shrink()
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover_fill(theme.raised)
        .children(tight.then(|| icon(&icons::GIT_FORK, 14.0).color(theme.muted).mr(6.0).a11y_hidden()))
        .help(texts.own_worktree)
        .child(apart);
    (Some(apart), branch)
}

fn sign(look: &Look) -> El {
    icon(&icons::GIT_BRANCH, 14.0).color(look.theme.muted).a11y_hidden()
}

/// The branch that a worktree of its own starts at, and is compared with later.
fn base(app: &App, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let found = app.repository().filter(|it| app.apart && !it.branches.is_empty())?;
    let chosen = app.base().or(found.branch.as_ref());
    let name = chosen.map_or_else(|| texts.no_branch.to_owned(), |it| format!("{} {it}", texts.from_branch));
    let options: Vec<ComboboxOption> =
        found.branches.iter().map(|it| ComboboxOption::new(it.clone(), it.clone())).collect();
    let trigger = row()
        .h(size::AROUND)
        .px(8.0)
        .gap(6.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover_fill(theme.raised)
        .cursor(Cursor::Pointer)
        .child(sign(look))
        .child(text(name).font(font::SMALL_MEDIUM).color(theme.muted).truncate().shrink());
    let choice = Combobox::new("base", &app.bases, &options, |app: &mut App| &mut app.bases)
        .label(texts.base_branch)
        .current(chosen.map(String::as_str))
        .search_placeholder(texts.search_branch)
        .empty_message(texts.nothing_found)
        .width(320.0)
        .trigger(trigger)
        .on_choose(|app: &mut App, id, _| app.base = Some(id.to_owned()))
        .build(&theme.kit, layer);
    Some(row().key("base-place").min_w(0.0).shrink().child(choice))
}

fn lists(app: &App, project: Option<&Project>, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    // A number behind a tab, grey, where one says something.
    let tab = |name: &str, key: &str, listed: Listed, count: Option<usize>| {
        let count = count.filter(|it| *it > 0);
        let shown = app.listed == listed;
        let color = if shown { look.theme.text } else { look.theme.muted };
        let face = row().key(key.to_owned()).h(size::ROW).px(10.0).center_y().radius(size::CONTROL_RADIUS);
        // The chosen one stands out like a button.
        let face = if shown { crucible_kit::raised(look, face) } else { face.hover_fill(look.theme.raised) };
        face.cursor(Cursor::Pointer)
            .role("tab")
            .label(count.map_or_else(|| name.to_owned(), |it| format!("{name}, {it}")))
            .a11y_selected(shown)
            .focusable(true)
            .gap(6.0)
            .child(text(name.to_owned()).font(font::UI_MEDIUM).color(color))
            .children(
                count.map(|it| text(it.to_string()).key("count").font(font::SMALL).color(look.theme.muted)),
            )
            .on_press(move |app: &mut App| app.list_on_page(listed))
    };
    let id = project.map(|it| it.id);
    let active = overview::all_of(app, id, Shelf::Active).len();
    let tabs = row()
        .key("lists")
        .w_full()
        // Without room for all of them in one line, they take two.
        .flex_wrap()
        .role("tablist")
        .child(tab(texts.threads, "threads-tab", Listed::Threads, Some(active)))
        // Only a project has any.
        .children(
            project.map(|it| tab(texts.actions, "actions-tab", Listed::Actions, Some(it.actions.len()))),
        )
        .children(project.map(|_| tab(texts.issues, "issues-tab", Listed::Issues, None)))
        .children(
            project.map(|it| tab(texts.pull_requests, "pulls-tab", Listed::Pulls, app.pulls.waiting(it.id))),
        )
        .children(project.map(|_| tab(texts.history, "history-tab", Listed::History, None)))
        .children(project.map(|_| tab(texts.names, "names-tab", Listed::Names, None)))
        .children(project.map(|_| tab(texts.releases, "releases-tab", Listed::Releases, None)))
        .children(project.map(|_| tab(texts.runs, "runs-tab", Listed::Runs, None)));
    let list = match (project, app.listed) {
        (Some(project), Listed::Actions) => actions(project, look),
        (Some(_), Listed::Pulls) => pulls::list(app, look),
        (Some(_), Listed::History) => crate::history::list(app, look, layer),
        (Some(_), Listed::Names) => crate::stand::list(app, look),
        (Some(_), Listed::Releases) => crate::releases::list(app, look),
        (Some(_), Listed::Issues) => crate::issues::list(app, look),
        (Some(_), Listed::Runs) => crate::runs::list(app, look),
        _ => threads(app, project.map(|it| it.id), look),
    };
    col().key("below").w_full().pt(12.0).gap(4.0).child(tabs).child(list)
}

/// The threads of this project alone, whatever the sidebar is limited to.
fn threads(app: &App, project: Option<ProjectId>, look: &Look) -> El {
    let texts = look.texts;
    let of = |shelf| overview::all_of(app, project, shelf);
    let (active, snoozed, settled) = (of(Shelf::Active), of(Shelf::Snoozed), of(Shelf::Settled));
    let list = col().key("threads").w_full().gap(1.0);
    if active.is_empty() && snoozed.is_empty() && settled.is_empty() {
        return list.child(hint(texts.no_threads, look));
    }
    let away = [("snoozed", texts.snoozed, snoozed), ("settled", texts.settled, settled)];
    let away = away.into_iter().filter(|it| !it.2.is_empty()).map(|(key, name, threads)| {
        let heading = row()
            .key("heading")
            .h(size::ROW)
            .px(10.0)
            .gap(6.0)
            .center_y()
            .child(text(name).font(font::SMALL).color(look.theme.muted))
            .child(text(threads.len().to_string()).font(font::SMALL).color(look.theme.muted));
        // Older ones are found by searching.
        let rows = threads.into_iter().take(20).map(|it| thread(app, it, look));
        col().key(key).w_full().pt(8.0).gap(1.0).child(heading).children(rows)
    });
    list.children(active.into_iter().map(|it| thread(app, it, look))).children(away)
}

fn thread(app: &App, thread: &Thread, look: &Look) -> El {
    let theme = &look.theme;
    let id = thread.id;
    let status = overview::status(app, thread);
    let title = if thread.title.is_empty() { look.texts.new_thread } else { &thread.title };
    let said = describe(status, thread.unread, app.now, look);
    line(id.to_string(), look)
        .role("button")
        .label(format!("{title}, {said}"))
        .focusable(true)
        .cursor(Cursor::Pointer)
        .child(
            text(title.to_owned())
                .font(if thread.unread { font::UI_MEDIUM } else { font::UI })
                .color(theme.text)
                .truncate()
                .grow(1.0)
                .shrink(),
        )
        .children(
            thread.branch.as_ref().map(|it| {
                text(it.clone()).font(font::SMALL).color(theme.muted).truncate().max_w(200.0).shrink()
            }),
        )
        .children(
            overview::span(thread.updated, app.now).map(|it| text(it).font(font::SMALL).color(theme.muted)),
        )
        .child(row().w(size::ICON).justify_end().children(symbol(status, thread.unread, look)))
        .on_press(move |app: &mut App| app.go_to(id))
}

fn actions(project: &Project, look: &Look) -> El {
    let theme = &look.theme;
    let id = project.id;
    let edit = button(look, look.texts.edit_actions, false, true, move |app: &mut App, tx: &mut Tx| {
        app.edit_actions(id, tx);
    });
    let rows = project.actions.iter().enumerate().map(|(index, it)| {
        let held = if cfg!(target_os = "macos") { "⌃" } else { "Alt+" };
        let keys = (index < 9).then(|| format!("{held}{}", index + 1));
        line(format!("action-{index}"), look)
            .child(text(it.name.clone()).font(font::UI).color(theme.text).truncate().max_w(200.0))
            .child(text(it.command.clone()).font(font::CODE).color(theme.muted).truncate().grow(1.0).shrink())
            .children(keys.map(|it| text(it).font(font::SMALL).color(theme.muted)))
    });
    col()
        .key("actions-list")
        .w_full()
        .gap(1.0)
        .child(hint(look.texts.actions_detail, look))
        .children(rows)
        .child(row().w_full().pt(8.0).child(spacer()).child(edit.key("edit-actions")))
}

fn line(key: String, look: &Look) -> El {
    row()
        .key(key)
        .w_full()
        .h(size::ROW + 4.0)
        .px(10.0)
        .gap(10.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover(look.theme.raised)
}

pub fn hint(said: &str, look: &Look) -> El {
    text(said.to_owned()).key("hint").font(font::UI).color(look.theme.muted).wrap().px(10.0).py(6.0)
}
