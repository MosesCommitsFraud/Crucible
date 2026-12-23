//! Looking for themes on an Open VSX that is made up, and installing them.

use crucible_theme::Named;
use rune::{Key, KeyEvent};
use serde_json::json;

use super::{Window, scene, texts};
use crate::settings::Page;
use crate::themes::search::tests::{Pages, manifest};
use crate::themes::{Choice, both};

fn dialog(pages: Pages) -> Window {
    let mut window = Window::sized((1280.0, 1000.0), |app| {
        *app = scene("settings");
        app.page = Some(Page::Appearance);
        app.theme_port.ask(pages);
    });
    window.click("/buttons/add");
    window.settle();
    window
}

fn write(window: &mut Window, words: &str) {
    window.rt.key(KeyEvent::from(Key::Text(words.into())));
}

fn is_there(window: &Window, end: &str) -> bool {
    window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with(end))
}

fn names(window: &Window) -> Vec<&str> {
    window.rt.state.themes.own.iter().map(|it| it.theme.name.as_str()).collect()
}

const CARD: &str = "/found/row-0/demo.quiet";

#[test]
fn an_extension_is_found_installed_and_updated() {
    let mut window = dialog(Pages::quiet());
    // The keyboard is in the field, and it searches when the user stops writing.
    write(&mut window, "quiet");
    window.wait("what was found", |window| is_there(window, CARD));
    assert!(window.shows("quiet themes") && window.shows("Calm colors"));
    window.click(&format!("{CARD}/foot/install"));
    window.until(|app| app.themes.adding.is_none());
    window.settle();
    assert_eq!(names(&window), ["Quiet", "Quiet Storm"]);
    assert!(window.shows(&texts().themes_added.replacen("{}", "2", 1)) && window.shows("Quiet, Quiet Storm"));
    assert_eq!(window.rt.state.settings.theme, both(Named::Crucible), "none is chosen yet");
    window.click("/collection-1/foot");
    window.settle();
    assert_eq!(window.rt.state.settings.theme.dark, Choice::Own(1));

    // Once more it takes the place of what is there, if the user wants that.
    window.click("/buttons/add");
    window.settle();
    window.click("/often/Nord");
    window.wait("that nothing is found", |window| window.shows(texts().market_unavailable));
    window.click("/market/field/text/theme-search");
    window.command('a');
    write(&mut window, "quiet");
    window.wait("what was found", |window| is_there(window, CARD));
    assert!(window.shows(texts().update));
    window.rt.state.themes.own[0].theme.name = "Mine".into();
    window.click(&format!("{CARD}/foot/install"));
    window.settle();
    window.click("/footer/buttons/cancel");
    window.settle();
    assert!(!window.shows(texts().update_themes_why));
    assert_eq!(names(&window), ["Mine", "Quiet Storm"]);
    window.click(&format!("{CARD}/foot/install"));
    window.settle();
    window.click("/buttons/act");
    window.until(|app| app.themes.adding.is_none());
    window.settle();
    assert_eq!(names(&window), ["Quiet", "Quiet Storm"]);
    assert!(window.shows(&texts().themes_updated.replacen("{}", "2", 1)));
    assert_eq!(window.rt.state.settings.theme.dark, Choice::Own(1), "it stays in use");
}

#[test]
fn an_extension_that_cannot_be_read_changes_nothing() {
    let mut pages = Pages::default();
    pages.offer("bad", json!({}), &manifest("bad", json!([{"path": "a.json"}])), b"no archive".to_vec());
    pages.find("bad", "downloadCount", &["bad"]);
    pages.find("bad", "rating", &[]);
    let mut window = dialog(pages);
    write(&mut window, "bad");
    window.wait("what was found", |window| is_there(window, "/found/row-0/demo.bad"));
    window.click("/demo.bad/foot/install");
    window.wait("what is wrong", |window| window.shows(texts().extension_not_opened));
    assert!(names(&window).is_empty() && is_there(&window, "/found/row-0/demo.bad"));

    // Another order is another search.
    window.click("/offers/sort/theme-sort-choice-trigger");
    window.settle();
    window.click_text(texts().best_rated);
    window.wait("that there is none", |window| window.shows(texts().no_themes_found));
    assert!(!window.shows(texts().extension_not_opened));

    // Escape empties the field first and closes the dialog then.
    window.click("/market/field/text/theme-search");
    window.press(Key::Escape);
    window.settle();
    assert!(!window.shows(texts().no_themes_found) && window.rt.state.themes.adding.is_some());
    window.press(Key::Escape);
    window.settle();
    assert!(window.rt.state.themes.adding.is_none() && window.rt.state.page.is_some());
}
