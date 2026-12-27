//! The threads by what they need of the user, and the row that says what it is.

use super::*;
use crate::demo::NOW;
use crate::overview::{Section, Wants};

const HOUR: Time = 3_600_000;

fn window(name: &str) -> Window {
    let mut window = Window::sized((1280.0, 1200.0), |app| *app = scene(name));
    window.settle();
    window
}

fn has(window: &Window, end: &str) -> bool {
    window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with(end))
}

/// What the row of a thread says below its title.
fn said(window: &Window, title: &str) -> String {
    let row = format!("/{}/", titled(&window.rt.state, title).id);
    let here = |it: &ElementInfo| it.path.contains(&row) && it.path.ends_with("/detail/said");
    let said = window.rt.elements().into_iter().find(|it| !it.exiting && here(it));
    said.and_then(|it| it.text).map(|it| it.to_string()).unwrap_or_else(|| panic!("no {title}"))
}

#[test]
fn a_chosen_project_has_its_threads_by_what_they_need() {
    let mut window = window("harbor");
    let harbor = window.rt.state.project().unwrap();
    assert!(!has(&window, "/working/heading"), "all projects stand in folders");
    window.rt.update(move |app, _| app.go_in_rail(Some(harbor)));
    window.settle();
    assert!(has(&window, "/pinned/heading") && has(&window, "/working/heading"));
    assert!(has(&window, "/idle/heading") && !has(&window, "/needs/heading"));
    // None of its threads is missing.
    let parts: usize = overview::sections(&window.rt.state).iter().map(|it| it.1.len()).sum();
    assert_eq!(parts, overview::of_project(&window.rt.state, harbor).len());
    assert_eq!(said(&window, "Dark mode"), titled(&window.rt.state, "Dark mode").branch.clone().unwrap());
}

#[test]
fn a_row_says_what_its_thread_waits_for() {
    let window = window("harbor-flat");
    assert_eq!(said(&window, "Rate limit"), "pnpm db:migrate");
    assert_eq!(said(&window, "Speed up zsh"), "How should the shell load nvm?");
    assert!(said(&window, "Cache search").starts_with(texts().plan_short));
    assert!(said(&window, "Upgrade to Node").starts_with("The connection"));
    // One that only has news says where it is.
    assert_eq!(said(&window, "Rewrite the quickstart"), "fieldnotes · main");
}

/// Whether a row has a sign for its state before its title.
fn signed(window: &Window, title: &str) -> bool {
    has(window, &format!("/{}/mark/glyph", titled(&window.rt.state, title).id))
}

#[test]
fn a_row_has_the_sign_of_its_state_and_none_for_old_news() {
    let mut window = window("harbor-flat");
    for title in ["Rate limit", "Speed up zsh", "Upgrade to Node", "Rewrite the quickstart", "Dark mode"] {
        assert!(signed(&window, title), "{title}");
    }
    assert!(!signed(&window, "Fix the flaky"), "nothing happens in it");
    window.rt.update(|app, _| {
        app.clock = || NOW;
        app.note_use();
        app.clock = || NOW + 12 * HOUR;
        app.note_use();
    });
    window.settle();
    assert!(!signed(&window, "Rewrite the quickstart") && signed(&window, "Upgrade to Node"));
}

#[test]
fn what_waits_comes_before_what_has_news() {
    let app = scene("harbor-flat");
    let needs = overview::sections(&app).into_iter().find(|it| it.0 == Section::Needs).unwrap().1;
    let looks: Vec<bool> = needs.iter().map(|it| overview::wants(&app, it) == Wants::Look).collect();
    assert!(looks.is_sorted() && looks.contains(&true) && looks.contains(&false));
    let asked: Vec<Time> =
        needs.iter().zip(&looks).filter(|it| !it.1).map(|it| overview::since(&app, it.0)).collect();
    assert!(asked.is_sorted_by(|one, next| one >= next), "the latest is on top");
}

#[test]
fn news_from_before_a_long_pause_ask_for_nobody_any_more() {
    let mut app = scene("harbor-flat");
    let id = titled(&app, "Rewrite the quickstart").id;
    let section = |app: &App| overview::section(app, &app.state.threads[&id]);
    app.clock = || NOW;
    app.note_use();
    app.clock = || NOW + 5 * HOUR;
    app.note_use();
    assert_eq!(section(&app), Section::Needs);
    app.clock = || NOW + 12 * HOUR;
    app.note_use();
    assert_eq!(section(&app), Section::Idle);
    assert!(app.state.threads[&id].unread, "it is still marked");
    // The user marked it themself.
    app.list.reminders.insert(id);
    assert_eq!(section(&app), Section::Needs);
}

#[test]
fn another_project_is_added_beside_the_list_only_without_the_bar() {
    let mut window = window("harbor");
    assert!(window.rt.state.settings.rail && !has(&window, "/tools/add"));
    window.rt.update(|app, _| app.settings.rail = false);
    window.settle();
    assert!(has(&window, "/tools/add"));
}

#[test]
fn of_several_notices_one_is_there_until_the_others_are_asked_for() {
    let mut window = window("harbor-notices");
    let first = |window: &Window| window.rect("said", |it| !it.exiting && it.path.ends_with("/foot/said"));
    let before = first(&window);
    assert!(!has(&window, "/foot/storage-warning"));
    window.click("/more-notices");
    window.settle();
    assert!(has(&window, "/foot/storage-warning"));
    assert_eq!(first(&window)[1], before[1], "it stays where it was pressed");
    window.click("/more-notices");
    window.settle();
    assert!(!has(&window, "/foot/storage-warning"));
}
