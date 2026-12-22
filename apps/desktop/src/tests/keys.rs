//! Shortcuts that move through the window, stop the agent and choose where it runs.

use rune::{Key, KeyEvent, Mods};

use super::{Window, scene, texts, with_daemon};
use crate::way::Board;

/// Control, or Command on macOS.
fn main_key() -> Mods {
    let mac = cfg!(target_os = "macos");
    Mods { cmd: mac, ctrl: !mac, ..Mods::NONE }
}

fn held(window: &mut Window, key: Key, mods: Mods) {
    window.rt.key(KeyEvent { key, mods });
    window.frame();
    window.settle();
}

fn within(window: &mut Window, area: &'static str) -> bool {
    let mut is = false;
    window.rt.update(|_, tx| is = tx.focus_within(area));
    is
}

#[test]
fn escape_stops_the_agent_while_nothing_is_written() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        window.send("wait");
        window.until(|app| app.open.is_some_and(|it| app.state.active_turn(it).is_some()));
        window.until(|app| app.chat.working());
        window.rt.update(|app, tx| app.write(tx));
        window.settle();

        // What is written is worth more, and a list closes first.
        window.press(Key::Text("x".into()));
        window.press(Key::Escape);
        assert!(window.rt.state.chat.working());
        window.rt.update(|app, tx| app.write(tx));
        window.settle();
        window.press(Key::Backspace);
        window.rt.update(|app, _| app.ask_to_delete(vec![app.open.unwrap()]));
        window.settle();
        window.press(Key::Escape);
        window.settle();
        assert!(window.rt.state.chat.working(), "only the question is closed");

        window.rt.update(|app, tx| app.write(tx));
        window.settle();
        window.press(Key::Escape);
        window.until(|app| app.open.is_some_and(|it| app.state.active_turn(it).is_none()));
    });
}

#[test]
fn f6_goes_through_the_parts_of_the_window() {
    let mut window = Window::new(|app| *app = scene("changes"));
    window.rt.update(|app, tx| app.write(tx));
    window.settle();
    assert!(within(&mut window, "composer"));
    let mut seen = Vec::new();
    for _ in 0..6 {
        held(&mut window, Key::Function(6), Mods::NONE);
        let areas = ["composer", "sidebar", "info", "panel", "drawer-place", "talk"];
        seen.push(areas.into_iter().find(|it| within(&mut window, it)).expect("it is somewhere"));
        if seen.last() == Some(&"composer") {
            break;
        }
    }
    assert!(seen.contains(&"sidebar") && seen.contains(&"talk"), "{seen:?}");
    assert_eq!(seen.last(), Some(&"composer"), "{seen:?}");
    held(&mut window, Key::Function(6), Mods { shift: true, ..Mods::NONE });
    assert!(within(&mut window, "talk"));
}

#[test]
fn the_way_is_gone_back_and_forth_with_keys() {
    let mut window = Window::new(|app| *app = scene("changes"));
    let first = window.rt.state.open.unwrap();
    let other = window.rt.state.state.threads.keys().copied().find(|it| *it != first).unwrap();
    window.rt.update(|app, _| app.open(other));
    window.settle();
    held(&mut window, Key::Text("[".into()), main_key());
    assert_eq!(window.rt.state.open, Some(first));
    held(&mut window, Key::Text("]".into()), main_key());
    assert_eq!(window.rt.state.open, Some(other));
}

#[test]
fn the_number_of_the_pull_request_is_copied_with_keys() {
    let clipboard = rune::clipboard::memory();
    let mut window = Window::new(|app| *app = scene("harbor-pull"));
    window.rt.use_clipboard(&clipboard);
    window.settle();
    assert_eq!(window.rt.state.board, Some(Board::Pulls));
    held(&mut window, Key::Text("k".into()), Mods { shift: true, ..main_key() });
    assert_eq!(clipboard.text().unwrap().as_str(), "#17");
}

#[test]
fn a_model_is_taken_by_the_keys_that_are_set() {
    let dir = tempfile::tempdir().unwrap();
    let keys = r#"[{ "key": "f7", "command": "modelPicker.jump.2", "when": "modelPickerOpen" }]"#;
    std::fs::write(dir.path().join("keybindings.json"), keys).unwrap();
    let mut window = Window::new(|app| {
        *app = scene("new");
        app.remember(dir.path()).unwrap();
    });
    window.click("/picker-trigger");
    window.settle();
    assert!(window.shows("F7"), "the line says so");
    window.press(Key::Function(7));
    window.settle();
    assert_eq!(window.rt.state.setup().model.as_deref(), Some("sonnet 5.5"));
    assert!(window.shows(texts().effort_high));
}

#[test]
fn the_list_of_computers_opens_with_keys() {
    let mut window = Window::sized((1280.0, 820.0), |app| *app = scene("joined-new"));
    window.settle();
    held(&mut window, Key::Text("h".into()), Mods { shift: true, ..main_key() });
    assert!(window.rt.state.choosing_place.is_some());
    assert!(window.shows(texts().run_on));
    window.press(Key::Escape);
    window.settle();
    assert!(window.rt.state.choosing_place.is_none());

    let before = window.rt.state.project();
    window.rt.update(|app, _| app.next_place_to_run());
    assert!(window.rt.state.project() != before && window.rt.state.wished);
}

#[test]
fn control_held_with_the_keys_goes_through_the_recent_threads() {
    let dir = tempfile::tempdir().unwrap();
    let keys = r#"[
        { "key": "ctrl+tab", "command": "thread.recent.next" },
        { "key": "ctrl+shift+tab", "command": "thread.recent.previous" },
        { "key": "f7", "command": "thread.recent.next" }
    ]"#;
    std::fs::write(dir.path().join("keybindings.json"), keys).unwrap();
    let mut window = Window::sized((1440.0, 900.0), |app| {
        *app = scene("harbor");
        app.remember(dir.path()).unwrap();
    });
    window.settle();
    let threads: Vec<_> = window.rt.state.state.threads.values().take(3).map(|it| it.id).collect();
    for thread in &threads {
        window.rt.update({
            let thread = *thread;
            move |app, _| app.go_to(thread)
        });
    }
    let [one, two, three] = threads[..] else { panic!("too few threads") };
    // Control on macOS as well.
    let hold = Mods { ctrl: true, ..Mods::NONE };
    let back = Mods { shift: true, ..hold };
    let let_go = |window: &mut Window| {
        let key = Key::Modifier { modifier: rune::Modifier::ControlLeft, pressed: false };
        window.rt.key_up(KeyEvent { key, mods: Mods::NONE });
        window.settle();
    };
    let listed = |window: &Window| window.rt.elements().iter().any(|it| it.path.contains("/recent-list/"));

    // A tap goes to the one before, and the next one back.
    held(&mut window, Key::Tab, hold);
    let_go(&mut window);
    assert_eq!(window.rt.state.open, Some(two));
    held(&mut window, Key::Tab, hold);
    let_go(&mut window);
    assert_eq!(window.rt.state.open, Some(three));

    // Held, it lists them, and each press goes on.
    held(&mut window, Key::Tab, hold);
    held(&mut window, Key::Tab, hold);
    assert!(listed(&window) && window.shows(texts().release_to_open));
    assert_eq!(window.rt.state.open, Some(three), "nothing opens before the keys are let go");
    let_go(&mut window);
    assert!(!listed(&window));
    assert_eq!(window.rt.state.open, Some(one));

    // The other way begins with the one that was left longest ago.
    held(&mut window, Key::Tab, back);
    let_go(&mut window);
    assert_eq!(window.rt.state.open, Some(two));
    held(&mut window, Key::Tab, hold);
    held(&mut window, Key::Tab, hold);
    window.press(Key::Escape);
    window.settle();
    assert!(!listed(&window));
    let_go(&mut window);
    assert_eq!(window.rt.state.open, Some(two));

    // Other keys have no list, as nothing says when they are let go.
    window.press(Key::Function(7));
    window.settle();
    assert_eq!(window.rt.state.open, Some(one));
}
