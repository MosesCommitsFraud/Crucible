//! What one goes to or chooses from: threads, projects, themes and settings.

use crucible_kit::Texts;
use crucible_proto::{Command, LinkKey, Project, ProjectId, SaidLine, Thread, ThreadState};
use crucible_theme::{Named, icons};

use super::items::{Below, Does, End, Item, Sign, Why};
use crate::app::App;
use crate::overview::{self, Shelf, shelf};
use crate::settings::{self, Brightness, Page};
use crate::shortcuts::Shortcut;
use crate::themes::Choice;

/// How many threads are offered before anything is typed.
const RECENT: usize = 12;

/// Those that were worked in last. The open one needs no way to it.
pub fn recent(app: &App, texts: &Texts) -> Vec<Item> {
    let mut threads: Vec<_> = app.state.threads.values().collect();
    threads.retain(|it| it.state != ThreadState::Archived && Some(it.id) != app.open);
    threads.sort_by_key(|it| std::cmp::Reverse(it.updated));
    threads.into_iter().take(RECENT).map(|it| thread(app, it, None, texts)).collect()
}

pub fn thread(app: &App, thread: &Thread, why: Option<Why>, texts: &Texts) -> Item {
    let id = thread.id;
    let title = if thread.title.is_empty() { texts.new_thread } else { &thread.title };
    let go = Item::act(id.to_string(), &icons::MESSAGE_SQUARE, title, move |app, _, tx| {
        app.go_to(id);
        app.write(tx);
    });
    let when = overview::ago(thread.updated, app.now, texts);
    let go = match why.is_some().then(|| overview::project(app, thread)).flatten() {
        Some(project) => go.about(&*project.name),
        None => go,
    };
    Item { of: Some(id), ..go.below(Below::Thread(id, why)).end(End::When(when)) }
}

/// The threads that can be linked to it.
pub fn linkable(app: &App, link: LinkKey, texts: &Texts) -> Vec<Item> {
    let item = |it: &Thread| {
        let title = if it.title.is_empty() { texts.new_thread } else { &it.title };
        let (id, linked) = (it.id, app.is_linked(it.id, link));
        let item = Item::act(id.to_string(), &icons::MESSAGE_SQUARE, title, move |app, _, _| {
            app.link_thread(id, link);
        });
        let place = app.thread_place(it).to_owned();
        let item = item.also(&[&place]).below(Below::Name(place)).off(linked);
        if linked { item.end(End::Linked) } else { item }
    };
    app.linkable(link.project).into_iter().map(item).collect()
}

/// The threads that are linked to it already.
pub fn linked(app: &App, link: LinkKey, texts: &Texts) -> Vec<Item> {
    app.threads_linked(link).into_iter().map(|it| thread(app, it, None, texts)).collect()
}

/// Where something was said.
pub fn said(app: &App, line: &SaidLine, words: &str, texts: &Texts) -> Option<Item> {
    let of = app.state.threads.get(&line.thread)?;
    let mut item = thread(app, of, None, texts);
    if let Some(project) = overview::project(app, of) {
        item = item.about(&*project.name);
    }
    let (said, words) = (line.clone(), words.to_owned());
    item.does =
        Item::act("", &icons::MESSAGE_SQUARE, "", move |app, _, tx| app.open_said(&said, &words, tx)).does;
    Some(item.below(Below::Said(line.text.clone(), line.own)))
}

/// Goes on where the user last was in a project, or begins there.
pub fn project(app: &App, project: &Project) -> Item {
    let id = project.id;
    let name = app.title_of(project);
    let mut item = Item::act(format!("project-{id}"), &icons::FOLDER, name, move |app, _, tx| {
        let own = |it: &&Thread| it.project.is_some_and(|it| app.is_same(it, id));
        let last = app.state.threads.values().filter(own);
        let last = last.filter(|it| shelf(app, it) == Shelf::Active).max_by_key(|it| it.updated);
        match last.map(|it| it.id) {
            Some(thread) => app.go_to(thread),
            None => app.new_thread(Some(app.starts_in(id))),
        }
        app.write(tx);
    });
    item.sign = Sign::Project(id);
    item.below(Below::Place(app.starts_in(id), false)).end(End::Pin(id, app.is_pinned(id)))
}

/// The projects to begin in: the pinned ones, the one in front, then the others. Of those that are one it is the
/// one a new thread starts in.
pub fn order(app: &App) -> Vec<ProjectId> {
    let here = app.project();
    let offered = overview::offered(app).into_iter();
    let mut projects: Vec<_> = offered.map(|it| app.starts_in(it.id)).collect();
    projects.sort_by_key(|it| (!app.is_pinned(*it), Some(*it) != here));
    projects
}

/// Where a new thread can work. Whoever pins a project here finds it where it was, so the order is that of `known`.
pub fn begin_in(app: &App, known: &[ProjectId], texts: &Texts) -> Vec<Item> {
    let here = app.project();
    let projects: Vec<_> = known.iter().filter_map(|it| app.state.projects.get(it)).collect();
    let pinned = projects.iter().filter(|it| app.is_pinned(it.id)).count();
    let numbers = (1..=9).map(Some).chain(std::iter::repeat(None));
    let begin = |(it, number): (&Project, Option<u8>)| {
        let item = project(app, it).below(Below::Place(it.id, here == Some(it.id)));
        let id = it.id;
        let begin = Item::act(format!("new-in-{id}"), &icons::FOLDER, "", move |app, _, tx| {
            app.new_thread(Some(id));
            app.write(tx);
        });
        Item { key: begin.key, does: begin.does, shortcut: number.map(Shortcut::Jump), ..item }
    };
    let mut items: Vec<_> = projects.into_iter().zip(numbers).map(begin).collect();
    let free =
        Item::act("new-in-none", &icons::MESSAGE_SQUARE_DASHED, texts.without_project, |app, _, tx| {
            app.new_free_thread(tx);
        });
    items.insert((pinned + 1).min(items.len()), free.keys(Shortcut::NewFree));
    items
}

pub fn themes(app: &App, texts: &Texts) -> Vec<Item> {
    let named = Named::ALL.map(Choice::Named).into_iter();
    let all = named.chain(app.themes.own.iter().map(|it| Choice::Own(it.id)));
    let item = |choice: Choice| {
        let has = |dark| app.themes.half(choice, dark).is_some();
        let key = match choice {
            Choice::Named(it) => format!("theme-{it:?}"),
            Choice::Own(id) => format!("theme-{id}"),
        };
        let name = app.themes.name(choice, texts);
        let item = Item::act(key, &icons::PALETTE, name, move |app, _, tx| app.pick_theme(choice, None, tx));
        let only = match (has(false), has(true)) {
            (true, false) => texts.for_light,
            (false, true) => texts.for_dark,
            _ => "",
        };
        item.about(only).end(End::Theme(choice, app.theme_of(app.dark.get()) == choice))
    };
    all.map(item).collect()
}

pub fn brightness(app: &App, texts: &Texts) -> Vec<Item> {
    let way = |key: &str, glyph, name, way: Brightness| {
        let item = Item::act(key, glyph, name, move |app, _, _| app.settings.brightness = way);
        item.end(if app.settings.brightness == way { End::Current } else { End::Nothing })
    };
    vec![
        way("system", &icons::MONITOR, texts.like_system, Brightness::System),
        way("light", &icons::SUN, texts.light, Brightness::Light),
        way("dark", &icons::MOON, texts.dark, Brightness::Dark),
    ]
}

/// What can be set for the project in front.
pub fn settings_of_project(app: &App, texts: &Texts) -> Vec<Item> {
    let Some(project) = app.project().and_then(|it| app.state.projects.get(&it)) else { return Vec::new() };
    let (id, pinned) = (project.id, app.is_pinned(project.id));
    let (glyph, name) =
        if pinned { (&icons::PIN_OFF, texts.unpin_project) } else { (&icons::PIN, texts.pin_project) };
    let pin = Item::act("pin-project", glyph, name, move |app, _, _| {
        app.run_for_alike(id, |project| Command::PinProject { project, pinned: !pinned });
    });
    let set = Item::act("project-settings", &icons::SETTINGS, texts.project_settings, move |app, _, _| {
        app.show_scope(Some(id));
        app.show_page(Page::Projects);
    });
    vec![pin.about(&*project.name), set.about(&*project.name)]
}

/// Everything that can be set.
pub fn settings(app: &App, texts: &Texts) -> Vec<Item> {
    let places = settings::places(app, texts).into_iter().enumerate();
    let item = |(at, it): (usize, settings::Place)| {
        let (page, name, [english, own]) = (it.page, it.name.clone(), it.terms());
        let about = if it.line.is_some() { page.name(texts) } else { "" };
        let item = Item::act(format!("setting-{at}"), page.sign(), name, move |app, _, tx| {
            app.go_to_setting(it.clone(), tx);
        });
        item.about(about).also(&[page.name(texts), english, own])
    };
    places.map(item).collect()
}

/// Pull requests of the project in front that wait.
pub fn waiting(app: &App) -> Vec<Item> {
    let Some(project) = app.project() else { return Vec::new() };
    let item = |it: &crucible_proto::Pull| {
        let number = it.number;
        let go =
            Item::act(format!("pull-{number}"), &icons::GIT_PULL_REQUEST, &*it.title, move |app, _, _| {
                app.go_to_pull(project, number);
            });
        go.about(format!("#{number}")).also(&[&number.to_string()])
    };
    app.waiting_pulls().iter().map(item).collect()
}

/// The same line on a list above the one it belongs to.
pub fn lifted(parent: &str, item: Item) -> Option<Item> {
    let Does::Act(_) = item.does else { return None };
    let stem = parent.trim_end_matches("...").trim_end_matches('…');
    let title =
        if stem == parent { format!("{stem}: {}", item.title) } else { format!("{stem} {}", item.title) };
    Some(Item { title, strong: None, terms: Vec::new(), ..item })
}
