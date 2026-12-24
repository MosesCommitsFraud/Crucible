//! Themes that share a card.

use crucible_theme::Named;
use rune::{Key, KeyEvent, Mods};

use super::{Window, scene, texts};
use crate::themes::{Choice, both};

/// Two for light and four for dark, numbered from one.
fn page() -> Window {
    Window::sized((1280.0, 1400.0), |app| {
        *app = scene("theme-variants");
        app.settings.theme = both(Named::Crucible);
    })
}

fn is_there(window: &Window, end: &str) -> bool {
    window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with(end))
}

fn in_use(window: &Window) -> (Choice, Choice) {
    let theme = window.rt.state.settings.theme;
    (theme.light, theme.dark)
}

const CRUCIBLE: Choice = Choice::Named(Named::Crucible);
const OPENER: &str = "/dark-of-open-vsx:demo.quiet";

#[test]
fn one_of_a_collection_is_chosen_from_its_fan() {
    let mut window = page();
    assert!(!is_there(&window, "/dark-5"));
    // The ball chooses what it shows, and the pointer on it opens the fan.
    window.click(OPENER);
    window.settle();
    assert_eq!(in_use(&window), (CRUCIBLE, Choice::Own(3)));
    window.click("/dark-5");
    window.settle();
    assert_eq!(in_use(&window), (CRUCIBLE, Choice::Own(5)));
    assert!(is_there(&window, "/dark-5"), "another can be tried right after");
    window.rt.pointer_move(5.0, 5.0);
    window.settle();
    assert!(!is_there(&window, "/dark-5"));
    // What is below works on the one that was chosen.
    window.click("/collection-1/foot/acts/edit");
    window.settle();
    assert_eq!(window.rt.state.themes.draft.as_ref().unwrap().name.text, "Quiet Wood");
}

#[test]
fn a_fan_is_reached_and_left_by_the_keyboard() {
    let mut window = page();
    window.click(OPENER);
    window.rt.pointer_move(5.0, 5.0);
    window.settle();
    window.press(Key::Tab);
    window.settle();
    assert!(!is_there(&window, "/dark-5"));
    window.rt.key(KeyEvent { key: Key::Tab, mods: Mods { shift: true, ..Mods::default() } });
    window.settle();
    assert!(is_there(&window, "/dark-5"), "the keyboard opens it too");
    window.press(Key::Tab);
    window.press(Key::Tab);
    window.press(Key::Enter);
    window.settle();
    assert_eq!(in_use(&window), (CRUCIBLE, Choice::Own(4)));
    window.press(Key::Escape);
    window.settle();
    assert!(!is_there(&window, "/dark-5") && window.rt.state.page.is_some());
    assert!(window.rt.elements().iter().any(|it| it.focused && it.path.ends_with(OPENER)));
    window.press(Key::Escape);
    window.settle();
    assert!(window.rt.state.page_list && window.rt.state.page.is_some());
    window.press(Key::Escape);
    window.settle();
    assert!(window.rt.state.page.is_none());
}

#[test]
fn some_of_a_collection_are_removed() {
    let mut window = page();
    window.click("/collection-1/foot");
    window.settle();
    assert_eq!(in_use(&window), (Choice::Own(1), Choice::Own(3)));
    window.click("/collection-1/foot/acts/remove");
    window.settle();
    window.click("/buttons/act");
    assert_eq!(window.rt.state.themes.own.len(), 6, "none is chosen yet");
    window.click("/variants/row-0/1");
    window.click("/variants/row-0/2");
    window.click("/variants/row-0/2");
    window.click("/variants/row-1/3");
    window.settle();
    assert!(window.shows(&texts().remove_chosen_themes.replace("{}", "2")));
    window.click("/buttons/act");
    window.settle();
    let left: Vec<u32> = window.rt.state.themes.own.iter().map(|it| it.id).collect();
    assert_eq!((left, in_use(&window)), (vec![2, 4, 5, 6], (CRUCIBLE, CRUCIBLE)));
    assert!(is_there(&window, "/collection-2"));
}
