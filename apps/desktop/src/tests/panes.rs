//! The settings beside the threads: what stays in use there, and the way from a page to the list and out again.

use rune::Key;

use super::{Window, scene, texts};
use crate::settings::Page;

fn has(window: &Window, end: &str) -> bool {
    window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with(end))
}

#[test]
fn the_threads_stay_in_use_beside_the_settings() {
    let mut window = Window::new(|app| *app = scene("conversation"));
    window.settle();
    let open = window.rt.state.open.unwrap();
    window.rt.update(|app, _| app.toggle_settings());
    window.settle();
    assert!(has(&window, "/settings/list/scrolled") && !has(&window, "/settings/body"));
    let other = window.rt.state.state.threads.keys().copied().find(|it| {
        *it != open && window.rt.elements().iter().any(|row| row.path.ends_with(&format!("/{it}")))
    });
    let other = other.expect("another thread in the list");
    window.click(&format!("/{other}"));
    window.settle();
    assert_eq!((window.rt.state.page, window.rt.state.open), (None, Some(other)));
}

#[test]
fn escape_goes_from_a_page_to_the_list_and_from_there_to_the_chat() {
    let mut window = Window::new(|app| *app = scene("conversation"));
    window.settle();
    window.rt.update(|app, _| app.toggle_settings());
    window.settle();
    window.click("/pages/group-General/Chat");
    window.settle();
    assert_eq!((window.rt.state.page, window.rt.state.page_list), (Some(Page::Chat), false));
    assert!(has(&window, "/composer/rows/sends"));
    window.press(Key::Escape);
    window.settle();
    assert!(window.rt.state.page_list && has(&window, "/pages/group-General/Chat"));
    window.press(Key::Escape);
    window.settle();
    assert_eq!(window.rt.state.page, None);
}

#[test]
fn a_wide_window_shows_the_list_beside_the_page() {
    let mut window = Window::sized((1700.0, 900.0), |app| *app = scene("conversation"));
    window.settle();
    window.rt.update(|app, _| app.toggle_settings());
    window.settle();
    assert!(has(&window, "/body/list/scrolled") && has(&window, "/body/main/slot-place/slot/title"));
    window.press(Key::Escape);
    window.settle();
    assert_eq!(window.rt.state.page, None);
}

#[test]
fn a_provider_has_a_page_of_its_own_where_there_is_little_room() {
    let mut window = Window::new(|app| {
        *app = scene("providers-states");
        app.agents.step = false;
    });
    window.settle();
    assert!(has(&window, "/both/list/all/kiro") && !has(&window, "/content/detail"));
    window.click("/all/kiro");
    window.settle();
    assert!(has(&window, "/content/detail") && !has(&window, "/both/list"));
    let back = texts().back_to.replacen("{}", texts().providers, 1);
    assert!(window.rt.elements().iter().any(|it| it.label.as_deref() == Some(back.as_str())));
    window.click("/bar/back");
    window.settle();
    assert!(has(&window, "/both/list/all/kiro"));
}

#[test]
fn a_small_window_gives_the_settings_the_room_of_the_threads() {
    let mut window = Window::sized(crate::settings::SMALLEST, |app| *app = scene("conversation"));
    window.settle();
    window.rt.update(|app, _| {
        app.sidebar = true;
        app.show_page(Page::Chat);
    });
    window.settle();
    assert!(!crate::sidebar::shown(&window.rt.state));
    // Its button brings the threads back, and the settings go.
    window.click("/toggle");
    window.settle();
    assert!(crate::sidebar::shown(&window.rt.state) && window.rt.state.page.is_none());
}
