//! What is set about the browser: where links open, what the address bar searches, how a new tab looks and whether
//! agents may use it.

use crucible_kit::Link;
use crucible_proto::Cookies;
use rune::{Key, KeyEvent, Mods};

use super::{Window, scene, texts};
use crate::browser::View;
use crate::browser::size::Size;
use crate::browser::wishes::Engine;
use crate::settings::Page;
use crate::tabs::Tab;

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

#[test]
fn a_profile_is_made_named_used_and_removed() {
    let mut window = page();
    let made = |window: &Window| window.rt.state.state.defaults.profiles.clone();
    for _ in 0..2 {
        window.click("/browsing/rows/profiles/head/add-profile-trigger");
        window.settle();
        window.click("/blank");
        window.settle();
    }
    let profiles = made(&window);
    let app = &window.rt.state;
    let new = app.texts(app.language.as_deref()).browser_profile_new;
    assert_eq!(
        profiles.iter().map(|it| it.name.as_str()).collect::<Vec<_>>(),
        [new.to_owned(), format!("{new} 2")]
    );
    let (id, second) = (profiles[0].id, profiles[1].id);
    window.click(&format!("/profile-{id}/said/name/held/field"));
    window.command('a');
    window.press(Key::Text("Work".into()));
    window.press(Key::Enter);
    window.settle();
    assert_eq!(made(&window)[0].name, "Work");
    window.click(&format!("/profile-{id}/profile-{id}-menu-trigger"));
    window.settle();
    window.click("/use");
    window.settle();
    assert_eq!(window.rt.state.usual_profile(), Cookies::Named(id));
    // Beside the open thread it can be another one.
    let beside = |window: &mut Window, which: Cookies| {
        window.rt.update(move |app, _| app.browse_as(which));
        window.settle();
    };
    beside(&mut window, Cookies::Named(second));
    let place = |window: &Window| window.rt.state.browser.place.clone().unwrap().1.2;
    assert_eq!(place(&window), Some(Cookies::Named(second)));
    window.click(&format!("/profile-{id}/profile-{id}-menu-trigger"));
    window.settle();
    window.click("/clear");
    window.settle();
    window.click("/act");
    window.rt.update(move |app, _| app.profile_cleared(Cookies::Named(id), true));
    window.settle();
    assert!(window.shows(&texts().profile_cleared.replacen("{}", "Work", 1)));
    // It only goes once what it kept is deleted.
    let remove = |window: &mut Window, done: bool| {
        window.click(&format!("/profile-{second}/profile-{second}-menu-trigger"));
        window.settle();
        window.click("/remove");
        window.settle();
        window.click("/act");
        window.settle();
        assert_eq!(made(window).len(), 2);
        window.rt.update(move |app, _| app.profile_cleared(Cookies::Named(second), done));
    };
    remove(&mut window, false);
    assert!(made(&window).len() == 2 && window.rt.state.problem.is_some());
    remove(&mut window, true);
    window.settle();
    assert_eq!(made(&window).len(), 1);
    // What is shown falls back to the usual one.
    assert!(place(&window).is_none());
}

#[test]
fn an_empty_tab_offers_the_last_pages_and_what_listens() {
    let mut window = Window::new(|app| *app = scene("browser-empty"));
    window.settle();
    let sent = |window: &Window| window.rt.state.browser.live.lock().unwrap().page.url.clone();
    assert_eq!(sent(&window), "about:blank");
    let elements = window.rt.elements();
    let text = |it: &str| elements.iter().any(|e| e.text.as_deref() == Some(it));
    for it in ["Settings", "docs.rs/rune", "postgres", "localhost:5432"] {
        assert!(text(it), "{it}");
    }
    let project = window.rt.state.thread().and_then(|it| it.project);
    window.click("/visit-0/forget");
    window.settle();
    assert_eq!(window.rt.state.visits.of(project).len(), 1);
    // A page that came is noted, one that did not is not.
    let come = |window: &mut Window, page: crucible_proto::BrowserPage| {
        window.rt.update(|app, _| {
            app.browser.live.lock().unwrap().page = page;
            app.browser_seen();
        });
    };
    let page = |url: &str| crucible_proto::BrowserPage { url: url.into(), ..Default::default() };
    come(&mut window, page("http://localhost:5173/new"));
    come(
        &mut window,
        crucible_proto::BrowserPage { failed: Some(String::new()), ..page("http://localhost:9/") },
    );
    come(&mut window, crucible_proto::BrowserPage { loading: true, ..page("http://localhost:8/") });
    let urls: Vec<_> = window.rt.state.visits.of(project).iter().map(|it| it.url.as_str()).collect();
    assert_eq!(urls, ["http://localhost:5173/new", "https://docs.rs/rune"]);
    window.rt.update(|app, _| app.browse_as(Cookies::Incognito));
    come(&mut window, page("https://example.com/secret"));
    assert_eq!(window.rt.state.visits.of(project).len(), 2);
}

#[test]
fn what_a_page_asks_is_answered_above_it() {
    use crucible_client::ScreenBytes;
    use crucible_proto::{Asking, BrowserAsk, BrowserSeen};
    let mut window = Window::new(|app| *app = scene("browser"));
    window.settle();
    let come = |window: &mut Window, seen: BrowserSeen| {
        let live = window.rt.state.browser.live.clone();
        crate::browser::take(ScreenBytes::Bytes(seen.encode()), &live, |_, _, _| {});
        window.rt.update(|app, tx| app.browser_heard(tx));
        window.settle();
    };
    let asked = |window: &Window| window.rt.state.browser.live.lock().unwrap().ask.is_some();
    let ask = |id, what| BrowserSeen::Asks(Some(BrowserAsk { id, text: "Sure?".into(), what }));
    come(&mut window, ask(1, Asking::Confirm));
    window.click("/browser-asks/acts/no");
    assert!(!asked(&window));
    // The keyboard is where the answer goes, and what was there is replaced by the next question.
    for (id, word) in [(2, "Ada"), (3, "Grace")] {
        come(&mut window, ask(id, Asking::Prompt { written: word.into() }));
        window.press(Key::Text("!".into()));
        window.settle();
        assert_eq!(window.rt.state.browser.answered(), format!("{word}!"));
    }
    window.press(Key::Enter);
    window.settle();
    assert!(!asked(&window));
    // What was copied there is on the user's clipboard.
    let clipboard = rune::clipboard::memory();
    window.rt.use_clipboard(&clipboard);
    come(&mut window, BrowserSeen::Copied("a link".into()));
    assert_eq!(clipboard.text().unwrap().as_str(), "a link");
}

#[test]
fn a_picture_of_a_page_goes_into_the_message() {
    use crucible_proto::{BrowserDownload, BrowserSeen, BrowserTaken};
    let mut window = Window::new(|app| {
        *app = scene("browser");
        app.language = rune::system_languages().first().cloned();
    });
    window.settle();
    let come = |window: &mut Window, taken: BrowserTaken| {
        let live = window.rt.state.browser.live.clone();
        let bytes = crucible_client::ScreenBytes::Bytes(BrowserSeen::Taken(taken).encode());
        assert!(crate::browser::take(bytes, &live, |_, _, _| {}));
        window.rt.update(|app, tx| app.browser_heard(tx));
        window.settle();
    };
    let there = |id: &str, film, cut| {
        let file = BrowserDownload { id: id.into(), name: format!("{id}.webm") };
        BrowserTaken::There { file, path: format!("/shots/{id}.webm"), film, cut }
    };
    // The button stops the recording then.
    let films = |window: &Window| {
        let stops = Some(texts().browser_film_stop);
        window.rt.elements().iter().any(|it| it.path.ends_with("/take") && it.label.as_deref() == stops)
    };
    let boxes = |window: &Window| {
        window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with("/browser-asks"))
    };
    window.rt.update(|app, _| app.take_page(true));
    come(&mut window, BrowserTaken::Films);
    assert!(films(&window) && !boxes(&window));
    window.rt.update(|app, _| app.take_page(false));
    come(&mut window, there("one", true, true));
    assert!(!films(&window) && window.shows(texts().browser_filmed_cut));
    window.click("/browser-asks/acts/yes");
    window.settle();
    assert!(!boxes(&window));
    let attached: Vec<_> = window.rt.state.attached().iter().map(|it| it.path.clone()).collect();
    assert_eq!(attached, ["/shots/one.webm"]);
    // Nothing is left of one that nobody wants.
    come(&mut window, there("two", false, false));
    assert!(window.shows(texts().browser_shot));
    window.click("/browser-asks/acts/no");
    window.settle();
    assert!(!boxes(&window) && window.rt.state.attached().len() == 1);
    // Why there is none is said by what was asked for.
    window.rt.update(|app, _| app.take_page(true));
    come(&mut window, BrowserTaken::Failed { said: "it is busy".into() });
    assert!(window.shows(texts().browser_no_film) && window.shows("it is busy"));
}

#[test]
fn words_are_looked_for_in_the_page() {
    use crucible_proto::BrowserSeen;
    let come = |window: &mut Window, seen: BrowserSeen| {
        let live = window.rt.state.browser.live.clone();
        crate::browser::take(crucible_client::ScreenBytes::Bytes(seen.encode()), &live, |_, _, _| {});
        window.rt.update(|app, tx| app.browser_heard(tx));
        window.settle();
    };
    let mut window = Window::new(|app| *app = scene("browser"));
    window.settle();
    window.rt.update(crate::app::App::find_in_page);
    window.settle();
    assert!(window.rt.elements().iter().any(|it| it.focused && it.path.contains("/page-find/")));
    window.press(Key::Text("tree".into()));
    window.settle();
    come(&mut window, BrowserSeen::Found(3));
    window.settle();
    assert!(window.shows("3"));
    come(&mut window, BrowserSeen::FoundAt(2));
    window.settle();
    assert!(window.shows("2/3"));
    come(&mut window, BrowserSeen::Found(0));
    window.settle();
    assert!(window.shows(super::texts().nothing_found));
    window.press(Key::Escape);
    window.settle();
    assert!(!window.rt.elements().iter().any(|it| !it.exiting && it.path.contains("page-finding")));
}

#[test]
fn a_page_an_agent_uses_does_not_close_unasked() {
    let mut window = Window::new(|app| *app = scene("browser"));
    window.settle();
    let shown = window.rt.state.panel.shown;
    assert!(matches!(shown, crate::tabs::Tab::Page(_)));
    let point = |window: &mut Window| {
        let at = crucible_proto::BrowserPointer { x: 1.0, y: 1.0, click: true };
        let agent = crate::browser::Agent { at, since: std::time::Instant::now(), count: 0 };
        window.rt.state.browser.live.lock().unwrap().agent = Some(agent);
    };
    point(&mut window);
    window.rt.update(|app, _| app.close_shown());
    window.settle();
    assert!(window.shows(texts().close_browser));
    window.click_text(texts().cancel);
    window.settle();
    assert_eq!(window.rt.state.panel.shown, shown);
    window.rt.update(|app, _| app.close_shown());
    window.settle();
    window.click("/buttons/act");
    window.settle();
    assert_ne!(window.rt.state.panel.shown, shown);
    // The user has the browser, so nobody is stopped.
    window.rt.state.browser.controlled = true;
    point(&mut window);
    let shown = window.rt.state.panel.shown;
    window.rt.update(|app, _| app.close_shown());
    window.settle();
    assert!(window.rt.state.doubt.is_none() && window.rt.state.panel.shown != shown);
}

#[test]
fn the_keyboard_comes_out_of_a_page() {
    let mut window = Window::new(|app| *app = scene("browser"));
    window.settle();
    window.rt.update(|_, tx| tx.focus(crate::browser::PAGE, false));
    window.settle();
    let at = |window: &Window, name: &str| {
        window.rt.elements().iter().any(|it| it.focused && it.path.contains(name))
    };
    window.press(Key::Escape);
    window.settle();
    assert!(at(&window, crate::browser::PAGE), "the page gets the key alone");
    window.rt.key(rune::KeyEvent { key: Key::Escape, mods: Mods { shift: true, ..Mods::default() } });
    window.settle();
    assert!(at(&window, crate::browser::ADDRESS));
}

/// A page as large as a small phone, with room around it.
fn phone() -> Window {
    let mut window = Window::sized((1440.0, 1200.0), |app| *app = scene("browser"));
    window.settle();
    window.rt.update(|app, _| app.view_browser(View { size: Size::of(0), ..app.browser.view }));
    window.settle();
    window
}

fn sides(window: &Window) -> (u16, u16) {
    window.rt.state.browser.view.size.map(|it| (it.width, it.height)).unwrap()
}

fn pull(window: &mut Window, edge: &str, (dx, dy): (f32, f32)) {
    let [x, y, wide, high] = window.rect(edge, |it| it.path.ends_with(edge));
    let (x, y) = (x + wide / 2.0, y + high / 2.0);
    window.rt.pointer_move(x, y);
    window.rt.pointer_down(x, y);
    window.frame();
    window.rt.pointer_move(x + dx, y + dy);
    window.frame();
    window.rt.pointer_up(x + dx, y + dy);
    window.settle();
}

#[test]
fn a_page_gets_a_size_of_its_own_as_large_as_it_was() {
    let mut window = Window::sized((1440.0, 1200.0), |app| *app = scene("browser"));
    window.settle();
    let own = |window: &mut Window, zoom| {
        window.rt.update(|app, _| app.view_browser(View { size: None, zoom, ..app.browser.view }));
        window.settle();
        window.rt.update(|app, _| app.toggle_devices());
        sides(window)
    };
    let usual = own(&mut window, 100);
    assert_eq!(own(&mut window, 200), usual, "its size is as it is seen, whatever the zoom");
}

#[test]
fn a_duplicated_page_looks_like_the_first() {
    let mut window = Window::new(|app| *app = scene("browser"));
    window.settle();
    window.rt.update(|app, _| {
        app.settings.browsing.zoom = 125;
        let shown = app.browser.shown.clone().unwrap();
        let usual = app.settings.browsing.view();
        assert_eq!(app.browser.page_of(&shown, usual).unwrap().1.zoom, 125);
    });
}

#[test]
fn a_page_is_dragged_larger_at_its_edges() {
    let mut window = phone();
    // It stays in the middle, so that both sides move.
    pull(&mut window, "/edge-right", (-20.0, 30.0));
    assert_eq!(sides(&window), (335, 667));
    pull(&mut window, "/edge-left", (-10.0, 0.0));
    assert_eq!(sides(&window), (355, 667));
    pull(&mut window, "/corner-left", (10.0, -30.0));
    assert_eq!(sides(&window), (335, 607));
    let right = window.rect("the right edge", |it| it.path.ends_with("/edge-right"));
    let place = window.rect("the page", |it| it.path.ends_with(crate::browser::PAGE));
    let middle = place[0] + place[2] / 2.0;
    assert!((right[0] + 4.0 - middle - 335.0 / 2.0).abs() < 1.0, "{right:?} {place:?}");

    window.rt.state.browser.keep_shape(true);
    pull(&mut window, "/edge-below", (0.0, 30.0));
    let (wide, high) = sides(&window);
    assert_eq!(high, 667);
    assert!((f32::from(wide) / f32::from(high) - 335.0 / 607.0).abs() < 0.01);
}

#[test]
fn the_arrows_make_a_page_larger_at_the_edge_with_the_keyboard() {
    let mut window = phone();
    let at = |window: &mut Window, edge: &'static str| window.rt.update(move |_, tx| tx.focus(edge, true));
    at(&mut window, "edge-left");
    window.press(Key::Left);
    window.press(Key::Down);
    assert_eq!(sides(&window), (385, 667));
    at(&mut window, "corner-right");
    let shift = Mods { shift: true, ..Mods::default() };
    window.rt.key(KeyEvent { key: Key::Down, mods: shift });
    window.press(Key::Right);
    window.settle();
    assert_eq!(sides(&window), (395, 717));
    // One that fills its place has no edges.
    window.rt.update(|app, _| app.view_browser(View { size: None, ..app.browser.view }));
    window.settle();
    assert!(!window.rt.elements().iter().any(|it| it.path.ends_with("/edge-left")));
}

#[test]
fn a_page_is_opened_with_the_logins_that_are_chosen() {
    let mut window = Window::sized((1280.0, 900.0), |app| *app = scene("browser"));
    window.rt.update(|app, _| app.show_beside(Tab::New));
    window.settle();
    assert_ne!(window.rt.state.profile_beside(), Cookies::Incognito);
    window.click("/profiles-trigger");
    window.settle();
    let last = window.rt.state.profiles_offered().len() - 1;
    window.click(&format!("/profile-{last}"));
    window.settle();
    assert_eq!(window.rt.state.profile_beside(), Cookies::Incognito);
    assert!(matches!(window.rt.state.panel.shown, Tab::Browser | Tab::Page(_)));
}

#[test]
fn escape_gives_up_what_was_written_into_the_address() {
    let mut window = Window::new(|app| *app = scene("browser"));
    window.settle();
    let was = window.rt.state.browser.address.text.to_string();
    let inside = |window: &Window| {
        window.rt.elements().iter().any(|it| it.focused && it.path.contains(crate::browser::ADDRESS))
    };
    window.rt.update(|_, tx| tx.focus(crate::browser::ADDRESS, false));
    window.settle();
    window.press(Key::Text("else".into()));
    assert!(inside(&window) && window.rt.state.browser.address.text != was);
    window.press(Key::Escape);
    window.settle();
    assert!(!inside(&window));
    assert_eq!(window.rt.state.browser.address.text, was);
}

#[test]
fn a_new_zoom_is_said_for_a_moment() {
    let mut window = Window::new(|app| *app = scene("browser"));
    window.settle();
    window.rt.state.clock = || 1_000;
    window.rt.update(|app, _| app.zoom_page(Some(true)));
    window.settle();
    assert!(window.shows("110%"));
    window.rt.state.clock = || 2_500;
    window.rt.update(|_, _| ());
    window.settle();
    assert!(window.rt.state.browser.zoomed().is_none());
    window.rt.update(|app, _| app.zoom_page(None));
    assert!(window.rt.state.browser.zoomed().is_some());
    // Nothing changes, so nothing is said.
    window.rt.state.clock = || 9_000;
    window.rt.update(|app, _| app.zoom_page(None));
    window.settle();
    assert!(window.rt.state.browser.zoomed().is_none());
}

#[test]
fn the_buttons_at_the_side_of_a_mouse_go_back_and_forward() {
    let mut window = Window::new(|app| *app = scene("browser"));
    window.settle();
    let first = window.rt.state.open;
    let other = window.rt.state.state.threads.keys().copied().find(|it| Some(*it) != first).unwrap();
    window.rt.update(move |app, _| app.open(other));
    window.settle();
    assert_eq!(window.rt.state.open, Some(other));
    let [x, y, ..] = window.rect("the chat", |it| it.path.ends_with("/chat"));
    let press = |window: &mut Window, (x, y): (f32, f32), button| {
        window.rt.button_down(x, y, button);
        window.rt.button_up(x, y, button);
        window.settle();
    };
    press(&mut window, (x + 40.0, y + 300.0), rune::PointerButton::Back);
    assert_eq!(window.rt.state.open, first);
    // Over the browser they are for its pages.
    let [x, y, wide, high] = window.rect("the page", |it| it.path.ends_with(crate::browser::PAGE));
    press(&mut window, (x + wide / 2.0, y + high / 2.0), rune::PointerButton::Forward);
    assert_eq!(window.rt.state.open, first);
    let [x, y, ..] = window.rect("the chat", |it| it.path.ends_with("/chat"));
    press(&mut window, (x + 40.0, y + 300.0), rune::PointerButton::Forward);
    assert_eq!(window.rt.state.open, Some(other));
}
