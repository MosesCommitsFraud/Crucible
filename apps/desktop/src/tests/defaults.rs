//! What new threads start with, and the times that a thread can be put off to.

use crucible_proto::{Chosen, Command, Day, Later, Mode, Start};
use rune::Key;

use super::{Window, scene, texts, with_daemon};
use crate::picker::{Wish, picked};
use crate::settings::Page;

fn chosen(account: &str, model: &str) -> Chosen {
    Chosen { account: account.into(), model: model.into(), effort: None, extras: Default::default() }
}

fn there(window: &Window, end: &str) -> bool {
    window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with(end))
}

/// The account and the model that a new thread takes.
fn takes(app: &crate::app::App) -> (String, String) {
    let (account, model) = picked(app, Wish::Message).unwrap();
    (account.id.clone(), model.id.clone())
}

fn page(name: &'static str) -> Window {
    let mut window = Window::sized((1280.0, 2400.0), |app| *app = scene(name));
    window.rt.update(|app, _| app.show_page(Page::Threads));
    window.settle();
    window
}

#[test]
fn a_new_thread_starts_as_it_is_set() {
    let mut app = scene("used-up");
    let project = app.thread().and_then(|it| it.project);
    let model = app.accounts_here().iter().find(|it| it.id == "codex").unwrap().models.last().unwrap();
    let model = chosen("codex", &model.id.clone());
    app.set_defaults(|it| {
        let (model, mode) = (Some(model.clone()), Some(Mode::ReadOnly));
        it.start = Start { model, mode, apart: Some(true), browser: None };
    });
    app.new_thread(project);
    assert_eq!(takes(&app), (model.account, model.model));
    assert_eq!((app.setup.mode, app.apart), (Mode::ReadOnly, true));
    // It is changed while the user writes, who has not chosen anything yet.
    app.set_defaults(|it| it.start.apart = None);
    assert!(!app.apart);
    // Once they have, it is theirs.
    app.wished = true;
    app.set_defaults(|it| it.start.mode = None);
    assert_eq!(app.setup.mode, Mode::ReadOnly);
}

#[test]
fn a_used_up_agent_is_stood_in_for_until_the_user_says_otherwise() {
    let mut window = Window::new(|app| {
        *app = scene("used-up");
        let project = app.thread().and_then(|it| it.project);
        let fallback = app.accounts_here().iter().find(|it| it.id == "codex").unwrap().models[0].id.clone();
        let usual = app.accounts_here().iter().find(|it| it.id == "claude").unwrap().models[0].id.clone();
        app.set_defaults(|it| it.start.model = Some(chosen("claude", &usual)));
        app.new_thread(project);
        assert_eq!(takes(app).0, "claude", "without a fallback, it stays");
        app.set_defaults(|it| it.fallback = Some(chosen("codex", &fallback)));
    });
    window.settle();
    assert_eq!(takes(&window.rt.state).0, "codex");
    assert!(there(&window, "/replaced"));
    window.click("/replaced/acts/default");
    window.settle();
    assert_eq!(takes(&window.rt.state).0, "claude");
    assert!(!there(&window, "/replaced"));
    // It does not come back while they write.
    window.rt.update(|app, _| app.start_again());
    assert_eq!(takes(&window.rt.state).0, "claude");
}

#[test]
fn what_new_threads_start_with_is_set_on_a_page() {
    let mut window = page("settings-threads");
    let start = |window: &Window| window.rt.state.state.defaults.start.clone();
    window.click("/start-mode");
    window.settle();
    window.click("/start-mode-readonly");
    window.settle();
    assert_eq!(start(&window).mode, Some(Mode::ReadOnly));
    window.click("/start-told");
    window.settle();
    // Opened with the mouse, the first press only shows where the keyboard is.
    window.press(Key::Down);
    window.press(Key::Down);
    window.press(Key::Enter);
    window.settle();
    let model = start(&window).model.expect("what was only there by itself is set with it");
    assert!(model.effort.is_some(), "{model:?}");
    window.click("/fallback-model");
    window.settle();
    window.press(Key::Down);
    window.press(Key::Enter);
    window.settle();
    assert!(window.rt.state.state.defaults.fallback.is_some());
    window.choose("start-apart", 1);
    assert_eq!(start(&window).apart, Some(true));
}

#[test]
fn the_times_to_put_a_thread_off_to_are_changed_one_by_one() {
    let mut window = page("settings-threads");
    let saved = |window: &Window| window.rt.state.state.defaults.later.clone();
    let before = saved(&window);
    window.click("/later-0/amounts/more");
    window.settle();
    assert!(saved(&window).contains(&Later::After(120)));
    window.choose("later-unit-0", 0);
    assert!(saved(&window).contains(&Later::After(2)));
    window.choose("later-1", 3);
    assert!(saved(&window).contains(&Later::At(Day::Monday, 9 * 60)), "{:?}", saved(&window));
    // Which one it is now is said beside it.
    assert!(window.shows(texts().later_twice));
    window.click("/later-0/end/remove");
    window.settle();
    assert_eq!(saved(&window).len(), before.len() - 1);
    for _ in before.len() - 1..Later::MOST {
        window.click("/more/add");
        window.settle();
    }
    assert!(window.shows(&texts().options_most.replace("{}", &Later::MOST.to_string())));
    window.click("/snooze-options/head/about/named/reset");
    window.settle();
    assert_eq!(saved(&window).len(), before.len());
}

#[test]
fn the_daemon_keeps_what_new_threads_start_with() {
    with_daemon(|profile| {
        let mut window = Window::connected(profile);
        window.rt.update(|app, _| app.show_page(Page::Threads));
        window.settle();
        window.click("/new-projects/rows/adds-in/field");
        window.press(Key::Text("~/code".into()));
        window.press(Key::Enter);
        window.click("/new-projects/rows/by-host/choice");
        window.settle();
        let mut second = Window::connected(profile);
        second.until(|app| app.state.defaults.folder == "~/code" && app.state.defaults.by_host);
        let defaults = second.rt.state.state.defaults.clone();
        assert!(second.rt.state.projects_folder().ends_with("code"));
        // The other window hears of it too.
        let folder = String::new();
        let next = Box::new(crucible_proto::Defaults { folder, ..*defaults });
        second.rt.update(|app, _| app.run(Command::SetDefaults { defaults: next.clone() }));
        window.until(|app| app.state.defaults.folder.is_empty() && app.folder.text.is_empty());
    });
}

#[test]
fn a_project_does_differently_what_is_set_for_it() {
    let mut window = page("settings-threads");
    let project = crate::overview::projects(&window.rt.state)[0].id;
    window.click("/scope-projects");
    window.settle();
    window.click(&format!("/scope-{project}"));
    window.settle();
    assert_eq!(window.rt.state.scope(), Some(project));
    window.choose("start-apart", 1);
    // What holds for all projects cannot be changed from there.
    window.click("/new-projects/rows/by-host/fixed/#0/choice");
    window.settle();
    let defaults = &window.rt.state.state.defaults;
    assert_eq!((defaults.start.apart, defaults.by_host), (None, false));
    assert_eq!(defaults.projects[&project].apart, Some(true));
    // Seen from all of them, it is said which one that is, and it leads there.
    window.rt.update(|app, _| app.show_scope(None));
    window.settle();
    window.click("/origin-apart");
    window.settle();
    window.click(&format!("/other-{project}/#0/open"));
    window.settle();
    assert_eq!(window.rt.state.scope(), Some(project));
    window.click("/start-apart/about/named/signs/reset");
    window.settle();
    assert!(window.rt.state.state.defaults.projects.is_empty());
}
