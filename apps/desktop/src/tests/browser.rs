//! What is set about the browser: where links open, what the address bar searches, how a new tab looks and whether
//! agents may use it.

use crucible_kit::Link;
use rune::{Key, Mods};

use super::{Window, scene};
use crate::browser::wishes::Engine;
use crate::settings::Page;

fn page() -> Window {
    let mut window = Window::sized((1280.0, 1600.0), |app| *app = scene("browser"));
    window.rt.update(|app, _| {
        app.machine.groups_off = Some(vec!["browser".into(), "browser-logins".into()]);
        app.show_page(Page::Browser);
    });
    window.settle();
    window
}

#[test]
fn agents_browse_where_the_user_lets_them() {
    let mut window = page();
    let project = window.rt.state.thread().and_then(|it| it.project);
    assert!(project.is_some() && !window.rt.state.agents_browse(project));
    window.click("/access/rows/agents/held/choice");
    window.settle();
    assert!(window.rt.state.agents_browse(project));
    // One project does it differently.
    window.rt.update(move |app, _| app.show_scope(project));
    window.settle();
    window.click("/access/rows/agents/held/choice");
    window.settle();
    assert!(!window.rt.state.agents_browse(project) && window.rt.state.agents_browse(None));
    assert_eq!(window.rt.state.own_start().and_then(|it| it.browser), Some(false));
    window.click("/agents/about/named/signs/reset");
    window.settle();
    assert!(window.rt.state.agents_browse(project));
}

#[test]
fn a_new_tab_and_a_search_are_as_the_user_set_them() {
    let mut window = page();
    window.choose("engine", Engine::ALL.len() - 1);
    window.settle();
    assert_eq!(window.rt.state.settings.browsing.engine, Engine::Own);
    window.click("/browsing/rows/search/field/written");
    window.press(Key::Text("https://a.example/?q=%s".into()));
    window.press(Key::Enter);
    window.settle();
    assert_eq!(window.rt.state.settings.browsing.searches(), "https://a.example/?q=%s");
    window.click("/browsing/rows/more/head");
    window.settle();
    window.click("/wished-device-trigger");
    window.settle();
    window.click("/device-0");
    window.settle();
    window.click("/size/fields/sides/turn");
    window.click("/size/fields/sides/width-well/width");
    window.command('a');
    window.press(Key::Text("700".into()));
    window.press(Key::Enter);
    window.settle();
    let size = window.rt.state.settings.browsing.size.unwrap();
    assert_eq!((size.width, size.height, size.device), (700, 375, None));
    assert_eq!(window.rt.state.settings.browsing.view().size, Some(size));
}

#[test]
fn links_open_where_the_user_likes() {
    let address = || Link::Web("https://example.com/a".into());
    let mut window = Window::new(|app| {
        *app = scene("harbor");
        app.settings.browsing.links_inside = true;
    });
    window.settle();
    window.rt.update(move |app, tx| app.follow_link(address(), tx));
    assert!(window.rt.take_url_requests().is_empty());
    assert!(window.rt.state.panel.shown == crate::tabs::Tab::Browser);
    window.rt.physical_input(rune::PhysicalInput::Modifiers(Mods { cmd: true, ..Mods::default() }));
    window.rt.update(move |app, tx| app.follow_link(address(), tx));
    assert_eq!(window.rt.take_url_requests(), ["https://example.com/a"]);
    // Only pages of the web have a place there.
    window.rt.physical_input(rune::PhysicalInput::Modifiers(Mods::default()));
    window.rt.update(|app, tx| app.follow_link(Link::Web("mailto:me@example.com".into()), tx));
    assert_eq!(window.rt.take_url_requests(), ["mailto:me@example.com"]);
}
