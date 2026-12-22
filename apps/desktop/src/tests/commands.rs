//! Commands of the palette that are nowhere else, or do the same as keys.

use super::*;

fn choose(window: &mut Window, name: &str) {
    window.command('k');
    window.settle();
    window.press(Key::Text(name.into()));
    window.press(Key::Enter);
    window.settle();
    assert!(window.rt.state.palette.is_none(), "{name}");
}

#[test]
fn the_palette_goes_on_from_where_the_keyboard_was() {
    let mut window = Window::new(|app| *app = scene("changes"));
    window.rt.update(|app, tx| app.write(tx));
    window.settle();
    let within = |window: &mut Window, area| {
        let mut is = false;
        window.rt.update(|_, tx| is = tx.focus_within(area));
        is
    };
    assert!(within(&mut window, "composer"));
    choose(&mut window, texts().focus_next_area);
    assert!(within(&mut window, "panel"));
    choose(&mut window, texts().focus_previous_area);
    assert!(within(&mut window, "composer"));
}

#[test]
fn a_session_is_started_again_and_lists_open_beside_the_chat() {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor"));
    window.settle();
    choose(&mut window, texts().show_issues_beside);
    assert_eq!(window.rt.state.panel.shown, Tab::Issues);
    choose(&mut window, texts().show_pulls_beside);
    assert_eq!(window.rt.state.panel.shown, Tab::Pulls);
    choose(&mut window, texts().restart_session);
    assert!(window.shows(texts().session_restarts) && window.shows(texts().session_restarts_detail));
}

#[test]
fn words_are_looked_for_in_the_page_that_is_shown() {
    let mut window = Window::new(|app| *app = scene("browser"));
    window.settle();
    choose(&mut window, texts().find_in_browser);
    assert!(window.rt.elements().iter().any(|it| it.path.contains("page-finding")));
}

#[test]
fn a_new_thread_begins_where_another_one_works() {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor"));
    window.settle();
    let of = window.rt.state.thread().unwrap().clone();
    let name = texts().new_thread_on.replacen("{}", &of.branch.unwrap(), 1);
    choose(&mut window, &name);
    let app = &window.rt.state;
    assert_eq!((app.open, app.shared_tree().map(|it| it.id)), (None, Some(of.id)));
    assert!(window.shows(texts().current_worktree));
}

#[test]
fn the_subagents_open_beside_the_chat_if_there_are_any() {
    let off = |window: &mut Window| {
        window.command('k');
        window.press(Key::Text(texts().show_agents.into()));
        window.settle();
        let line = window.rt.elements().into_iter().find(|it| it.path.ends_with("/subagents")).unwrap();
        window.press(Key::Enter);
        window.settle();
        line.path
    };
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor-subagents"));
    window.rt.state.panel.shown = Tab::Changes;
    off(&mut window);
    assert_eq!(window.rt.state.panel.shown, Tab::Subagents);
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor"));
    off(&mut window);
    assert!(window.rt.state.palette.is_some(), "there are none");
}

#[test]
fn a_new_project_gets_a_private_repository_if_its_box_is_ticked() {
    let mut window = Window::new(|app| *app = scene("harbor-add-private"));
    window.settle();
    let hosted = |window: &Window| window.rt.state.palette.as_ref().unwrap().hosted();
    let on = |host: &str| texts().create_private_on.replacen("{}", host, 1);
    assert!(window.shows(&on("GitHub")) && window.shows(&on("GitLab")) && !window.shows(&on("Bitbucket")));
    assert!(window.shows("mira/lighthouse"));
    assert_eq!(hosted(&window), None);
    window.press(Key::Down);
    window.press(Key::Enter);
    window.settle();
    let wished = hosted(&window).unwrap();
    assert_eq!((wished.host.kind, wished.repository.as_str()), (HostKind::Github, "mira/lighthouse"));
    assert!(wished.private);
    // Only one of them has it.
    window.press(Key::Down);
    window.press(Key::Enter);
    assert_eq!(hosted(&window).unwrap().host.kind, HostKind::Gitlab);
    window.press(Key::Enter);
    assert_eq!(hosted(&window), None);
}
