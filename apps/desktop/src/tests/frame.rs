//! What stands around the chat: the row above it, the edge of the list and the infos.

use super::*;

fn has(window: &Window, end: &str) -> bool {
    window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with(end))
}

fn open(title: &str) -> Window {
    let title = title.to_owned();
    let mut window = Window::sized((1280.0, 820.0), move |app| {
        *app = scene("harbor");
        let id = titled(app, &title).id;
        app.open(id);
    });
    window.settle();
    window
}

/// Pulls something sideways, and looks at the window before it lets go.
fn pull(window: &mut Window, path: &str, by: f32, held: impl FnOnce(&Window)) {
    let [x, y, wide, high] = window.rect(path, |it| it.path.ends_with(path));
    let (x, y) = (x + wide / 2.0, y + high / 2.0);
    window.rt.pointer_move(x, y);
    window.rt.pointer_down(x, y);
    window.frame();
    for step in 1..=4 {
        window.rt.pointer_move(x + by * step as f32 / 4.0, y);
        window.frame();
    }
    held(window);
    window.rt.pointer_up(x + by, y);
    window.settle();
}

fn list(window: &Window) -> Option<f32> {
    let elements = window.rt.elements();
    elements.iter().find(|it| !it.exiting && it.path.ends_with("/window/sidebar")).map(|it| it.rect[2])
}

#[test]
fn the_title_opens_the_menu_of_its_thread_and_renames_in_place() {
    let mut window = open("Sync offline edits on reconnect");
    window.click("/header/actions");
    window.settle();
    assert!(window.rt.state.list.menu.is_some());
    window.click("/rows/rename");
    window.settle();
    assert!(has(&window, "/header/rename") && window.rt.state.list.renaming.is_none());
    window.press(Key::Escape);
    window.settle();
    assert!(!has(&window, "/header/rename"));

    // The menu opens where the pointer is too, and from the list the name is changed there.
    window.click_secondary("/chat/header");
    assert!(window.rt.state.list.menu.is_some());
    window.press(Key::Escape);
    window.settle();
    let id = window.rt.state.open.unwrap();
    window.click_secondary(&format!("/{id}"));
    window.click("/rows/rename");
    window.settle();
    assert!(!has(&window, "/header/rename") && window.rt.state.list.renaming.is_some());
}

#[test]
fn a_double_click_on_the_title_renames_and_two_slow_ones_do_not() {
    let mut window = open("Sync offline edits on reconnect");
    window.rt.state.clock = || 0;
    window.click("/header/actions");
    window.click("/header/actions");
    window.settle();
    assert!(has(&window, "/header/rename") && window.rt.state.list.menu.is_none());
    window.press(Key::Escape);
    window.settle();

    window.click("/header/actions");
    window.settle();
    window.rt.state.clock = || 2_000;
    window.click("/header/actions");
    window.settle();
    assert!(!has(&window, "/header/rename") && window.rt.state.list.menu.is_none());
}

#[test]
fn the_way_to_a_task_leads_back_to_who_gave_it() {
    let mut window = open("Sync offline edits on reconnect");
    let (task, parent) = (window.rt.state.open.unwrap(), titled(&window.rt.state, "Export notes as CSV").id);
    assert!(!has(&window, "/header/above"));
    window.rt.update(move |app, _| {
        app.tasks.insert(task, parent);
    });
    window.settle();
    window.click("/header/above");
    assert_eq!(window.rt.state.open, Some(parent));
}

#[test]
fn the_edge_of_the_list_makes_it_wider_and_closes_it() {
    let mut window = open("Sync offline edits on reconnect");
    assert_eq!(list(&window), Some(256.0));
    pull(&mut window, "/edge-of-list", 60.0, |window| assert_eq!(list(window), Some(316.0)));
    assert_eq!(list(&window), Some(316.0));
    // The chat keeps its room, and the list stays wide enough for its rows.
    pull(&mut window, "/edge-of-list", 700.0, |_| {});
    assert_eq!(list(&window), Some(640.0));
    pull(&mut window, "/edge-of-list", -500.0, |window| assert_eq!(list(window), Some(208.0)));

    // Far enough it is gone, but not before it is let go.
    pull(&mut window, "/edge-of-list", -190.0, |window| {
        assert_eq!(list(window), None);
        assert!(window.rt.state.sidebar);
    });
    assert!(!window.rt.state.sidebar && !has(&window, "/edge-of-list"));
    pull(&mut window, "/bring-back", 30.0, |window| assert_eq!(list(window), None));
    assert_eq!(list(&window), None);
    pull(&mut window, "/bring-back", 300.0, |window| assert_eq!(list(window), Some(300.0)));
    assert_eq!(list(&window), Some(300.0));

    window.click("/edge-of-list");
    window.click("/edge-of-list");
    window.settle();
    assert_eq!(list(&window), Some(size::SIDEBAR));
    window.click("/toggle-place/toggle");
    window.settle();
    window.click("/bring-back");
    window.settle();
    assert_eq!(list(&window), Some(size::SIDEBAR));
}

#[test]
fn a_window_that_gets_narrow_takes_from_the_list_first() {
    let mut window = Window::sized((860.0, 700.0), |app| {
        *app = scene("harbor");
        app.list.edge.wide = Some(400.0);
    });
    window.settle();
    assert_eq!(list(&window), Some(220.0));
    let mut window = Window::sized((1280.0, 700.0), |app| {
        *app = scene("harbor");
        app.list.edge.wide = Some(400.0);
    });
    window.settle();
    assert_eq!(list(&window), Some(400.0));
}

#[test]
fn the_infos_go_for_one_thread_and_come_back_with_the_button() {
    let mut window = open("Sync offline edits on reconnect");
    let send = |window: &Window| window.rect("send", |it| it.path.ends_with("/controls/send"))[0];
    assert!(has(&window, "/info-side/info"));
    let beside = send(&window);
    window.click("/panels/details");
    window.settle();
    assert!(!has(&window, "/info-side/info") && !window.rt.state.info);
    assert!(send(&window) > beside, "the chat takes the room");
    let other = titled(&window.rt.state, "Fix the flaky checkout test").id;
    window.rt.update(move |app, _| app.open(other));
    window.settle();
    assert!(has(&window, "/info-side/info"));
    window.command('b');
    window.settle();
    assert!(has(&window, "/info-side/info"));
}

#[test]
fn without_a_project_the_window_says_how_to_begin() {
    let mut window = Window::new(|app| *app = scene("harbor-empty"));
    window.settle();
    assert!(window.shows(texts().first_steps) && !has(&window, "/controls/send"));
    window.click("/choices/add-project");
    window.settle();
    assert!(window.shows(texts().sources) && window.shows(texts().local_folder));
    // Back to the whole palette, and out of it.
    window.press(Key::Escape);
    window.press(Key::Escape);
    window.settle();
    window.click("/choices/without-project");
    window.settle();
    assert!(window.rt.state.free && has(&window, "/controls/send"));
}
