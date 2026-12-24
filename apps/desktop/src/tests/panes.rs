//! The settings beside the threads: what stays in use there, and the way from a page to the list and out again.

use rune::Key;

use super::{Window, scene, texts};
use crate::link::News;
use crate::reason::own;
use crate::settings::Page;

/// Not wide enough for the list and a page beside each other.
const NARROW: (f32, f32) = (1100.0, 820.0);

fn has(window: &Window, end: &str) -> bool {
    window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with(end))
}

#[test]
fn the_threads_stay_in_use_beside_the_settings() {
    let mut window = Window::sized(NARROW, |app| *app = scene("conversation"));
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
    let mut window = Window::sized(NARROW, |app| *app = scene("conversation"));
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
fn the_licenses_lead_back_to_the_page_about_the_program() {
    for size in [NARROW, (1600.0, 1000.0)] {
        let mut window = Window::sized(size, |app| {
            *app = scene("conversation");
            app.show_page(Page::About);
        });
        window.settle();
        let back = if size == NARROW { "/settings/bar/back" } else { "/slot/above/back" };
        for by_key in [true, false] {
            window.click("/rows/licenses/view");
            window.settle();
            assert_eq!(window.rt.state.page, Some(Page::Licenses));
            assert!(has(&window, "/licenses/rows/work-0/line/head"));
            if by_key {
                window.press(Key::Escape)
            } else {
                window.click(back)
            }
            window.settle();
            assert_eq!((window.rt.state.page, window.rt.state.page_list), (Some(Page::About), false));
        }
    }
}

#[test]
fn a_license_unfolds_and_the_search_finds_it() {
    let mut window = Window::sized((1280.0, 2000.0), |app| {
        *app = scene("conversation");
        app.show_page(Page::Licenses);
    });
    window.settle();
    let search = |window: &mut Window, words: &str| {
        window.rt.update(|_, tx| tx.focus("licenses-search", true));
        window.settle();
        window.command('a');
        window.press(Key::Text(words.into()));
        window.settle();
    };
    search(&mut window, "openmono");
    assert!(window.shows("OpenMono") && !window.shows("serde"));
    window.click("/line/head");
    window.settle();
    assert!(has(&window, "/body/part-1"), "what it is about, and its license");
    search(&mut window, "nowhere");
    assert!(window.shows(texts().licenses_none));
}

#[test]
fn the_list_and_a_page_make_way_for_each_other() {
    let mut window = Window::sized(NARROW, |app| *app = scene("conversation"));
    window.settle();
    window.rt.update(|app, _| app.toggle_settings());
    window.settle();
    let leaves = |window: &Window, end: &str| {
        window.rt.elements().iter().any(|it| it.exiting && it.path.ends_with(end))
    };
    let frames = |window: &mut Window, seconds: f32| {
        (0..(seconds * 60.0) as usize).for_each(|_| window.frame());
    };
    window.click("/pages/group-General/Chat");
    frames(&mut window, 0.05);
    assert!(leaves(&window, "/settings/list") && has(&window, "/settings/body"));
    frames(&mut window, 0.25);
    assert!(!leaves(&window, "/settings/list"));
    window.press(Key::Escape);
    frames(&mut window, 0.05);
    assert!(leaves(&window, "/settings/body") && has(&window, "/settings/list"));
    frames(&mut window, 0.25);
    assert!(!leaves(&window, "/settings/body"));
}

#[test]
fn a_wide_window_shows_the_list_beside_the_page() {
    let mut window = Window::new(|app| *app = scene("conversation"));
    window.settle();
    window.rt.update(|app, _| app.toggle_settings());
    window.settle();
    assert!(has(&window, "/body/list/scrolled") && has(&window, "/slot/about/title"));
    // All of the list is in sight, and it takes the height there is.
    let last = window.rect("the last page", |it| it.path.ends_with("/pages/group-Program/Archive"));
    let end = last[1] + last[3];
    assert!((740.0..=820.0).contains(&end), "{end}");
    assert!(!has(&window, "/bar/close"), "the way in is the way out");
    window.press(Key::Escape);
    window.settle();
    assert_eq!(window.rt.state.page, None);
    let gear = |window: &mut Window| {
        window.click("/ways/settings");
        window.settle();
        window.rt.state.page
    };
    assert!(gear(&mut window).is_some() && gear(&mut window).is_none());
}

#[test]
fn a_provider_has_a_page_of_its_own_where_there_is_little_room() {
    let mut window = Window::sized(NARROW, |app| {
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

#[test]
fn nothing_of_the_chat_lies_over_the_settings() {
    let mut window = Window::new(|app| {
        *app = scene("conversation");
        app.problem = Some(own(&"The folder is gone."));
    });
    window.settle();
    assert!(has(&window, "/pill"));
    window.rt.update(|app, _| app.toggle_settings());
    window.settle();
    assert!(!has(&window, "/pill") && !window.shows("The folder is gone."));
    // It is still there to be put away where it belongs.
    window.rt.update(|app, _| app.toggle_settings());
    window.settle();
    window.click("/problem/acts/dismiss");
    window.settle();
    assert_eq!(window.rt.state.problem, None);
}

#[test]
fn a_lost_connection_is_said_in_the_chat_until_the_daemon_is_back() {
    let mut window = Window::new(|app| *app = scene("conversation"));
    let lost = || crucible_proto::Failure::from(crucible_client::ClientError::Disconnected);
    window.rt.update(|app, _| app.hear(News::Problem(lost())));
    window.settle();
    assert!(has(&window, "/problem") && window.shows(texts().disconnected));
    window.rt.update(|app, _| app.hear(crucible_client::Update::Resumed.into()));
    window.settle();
    assert!(window.rt.state.problem.is_none() && !has(&window, "/problem"));
    // A page has no word for it, the list says it there.
    window.rt.update(|app, tx| {
        app.go_to_pulls(tx);
        app.hear(News::Problem(lost()));
    });
    window.settle();
    assert!(!has(&window, "/problem-place"));
}
