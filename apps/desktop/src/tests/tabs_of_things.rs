//! Files and pages as tabs of their own, and tabs that are opened again.

use crucible_files::Change;
use crucible_proto::{BrowserTab, Cookies};
use rune::{Key, KeyEvent, Mods, Tx};

use super::*;
use crate::tabs::{Name, Panel};

fn file(path: &str) -> Tab {
    Tab::File(Name::of(path))
}

fn page(id: &str) -> Tab {
    Tab::Page(Name::of(id))
}

fn window(name: &'static str) -> Window {
    let mut window = Window::sized((1440.0, 900.0), move |app| *app = scene(name));
    window.settle();
    window
}

fn open(window: &mut Window, path: &'static str) {
    window.rt.update(move |app, tx| app.open_file(path, None, tx));
    window.settle();
}

fn panel(window: &Window) -> &Panel {
    &window.rt.state.panel
}

fn reopen(window: &mut Window) {
    let mods = Mods { cmd: true, shift: true, ..Mods::default() };
    window.rt.key(KeyEvent { key: Key::Command('t'), mods });
    window.settle();
}

fn told(id: &str) -> BrowserTab {
    BrowserTab { id: id.into(), url: format!("http://localhost:{id}/"), title: String::new(), opener: None }
}

#[test]
fn every_file_has_a_tab_and_the_first_takes_the_place_of_the_list() {
    let mut window = window("harbor-files-tab");
    assert_eq!(panel(&window).tabs, [Tab::Files]);
    open(&mut window, "src/queue.ts");
    open(&mut window, "src/sync.ts");
    assert_eq!(panel(&window).tabs, [file("src/queue.ts"), file("src/sync.ts")]);
    window.click("/open-tabs/file-src:queue.ts");
    window.settle();
    assert_eq!(window.rt.state.files.opened(), Some("src/queue.ts"));
    // A folder on the way takes the place of its file.
    window.rt.update(|app, tx| app.go_to_folder("src", tx));
    window.settle();
    assert_eq!(panel(&window).tabs, [file("src/"), file("src/sync.ts")]);
    window.click("/open-tabs/file-src:sync.ts");
    window.settle();
    window.click("/open-tabs/file-src:");
    window.settle();
    eprintln!(
        "DBG {:?} {:?}",
        panel(&window),
        window
            .rt
            .elements()
            .iter()
            .filter(|it| it.path.contains("/open-tabs/file-src:"))
            .map(|it| (it.path.clone(), it.rect))
            .collect::<Vec<_>>()
    );
    assert_eq!((window.rt.state.files.opened(), window.rt.state.files.gone_to()), (None, Some("src")));

    // The tabs go where the files go.
    let thread = window.rt.state.open.unwrap();
    let moved = Change::Move { from: "src".into(), to: "lib".into() };
    window.rt.update(move |app, _| app.file_changed(thread, moved, Ok(())));
    assert_eq!(panel(&window).tabs, [file("lib/"), file("lib/sync.ts")]);
    window.rt.update(|app, _| app.drop_file_tabs("lib"));
    assert_eq!((panel(&window).tabs.as_slice(), panel(&window).open), (&[Tab::Files][..], true));
}

#[test]
fn every_page_of_the_browser_has_a_tab() {
    let mut window = window("browser");
    assert_eq!(
        (panel(&window).tabs.as_slice(), panel(&window).shown),
        (&[page("1"), page("2")][..], page("2"))
    );
    assert!(window.shows("Writer") && window.shows("Settings"));

    // One that opens is shown, and one that ends by itself takes its tab along.
    window.rt.update(|app, _| app.browsed(None, Ok((["1", "2", "3"].map(told).to_vec(), Some("3".into())))));
    window.settle();
    assert_eq!(
        (panel(&window).tabs.len(), panel(&window).shown),
        (3, page("2")),
        "without a daemon none is opened"
    );
    window.rt.update(|app, _| app.browsed(None, Ok((["1", "3"].map(told).to_vec(), None))));
    window.settle();
    assert_eq!(
        (panel(&window).tabs.as_slice(), panel(&window).shown),
        (&[page("1"), page("3")][..], page("3"))
    );

    window.click("/open-tabs/page-3/ends/close");
    window.settle();
    assert_eq!(panel(&window).tabs, [page("1")]);
    // The browser names it until it is closed.
    window.rt.update(|app, _| app.browsed(None, Ok((["1", "3"].map(told).to_vec(), None))));
    assert_eq!(panel(&window).tabs, [page("1")]);
    window.click("/open-tabs/page-1/ends/close");
    window.settle();
    assert!(!panel(&window).open && window.rt.state.float().is_none());
}

#[test]
fn a_page_that_closes_leads_back_to_the_one_that_opened_it() {
    let all = || {
        let from = |id: &str, opener: &str| BrowserTab { opener: Some(opener.into()), ..told(id) };
        vec![told("1"), from("2", "1"), told("3")]
    };
    // By itself, or because the user closes it.
    for by_user in [false, true] {
        let mut window = window("browser");
        window.rt.update(move |app, _| app.browsed(None, Ok((all(), None))));
        window.settle();
        assert_eq!(panel(&window).shown, page("2"));
        if by_user {
            window.click("/open-tabs/page-2/ends/close");
        } else {
            let left = vec![told("1"), told("3")];
            window.rt.update(move |app, _| {
                app.browser.live.lock().unwrap().tabs = Some(left);
                app.browser_seen();
                assert_eq!(app.browser.next(), Some("1"));
            });
        }
        window.settle();
        assert_eq!(panel(&window).tabs, [page("1"), page("3")]);
        assert_eq!(panel(&window).shown, page("1"));
    }
}

#[test]
fn a_browser_that_was_started_anew_has_none_of_its_pages() {
    let mut window = window("browser");
    window.rt.update(|app, _| {
        app.browse_anew();
        app.browsed(None, Ok((Vec::new(), None)));
    });
    window.settle();
    assert_eq!((panel(&window).tabs.as_slice(), panel(&window).shown), (&[Tab::Browser][..], Tab::Browser));
    // Another thread of the project gets them once it shows the browser, not before.
    window.rt.update(|app, _| {
        app.show_beside(Tab::Files);
        app.drop_tabs(&[Tab::Browser]);
        app.browsed(None, Ok((vec![told("7")], None)));
    });
    assert_eq!(panel(&window).tabs, [Tab::Files]);
    window.rt.update(|app, _| app.toggle_browser());
    assert_eq!(
        (panel(&window).tabs.as_slice(), panel(&window).shown),
        (&[Tab::Files, page("7")][..], page("7"))
    );
}

#[test]
fn the_keys_open_what_was_closed_last_again() {
    let mut window = window("harbor-files-tab");
    open(&mut window, "src/queue.ts");
    open(&mut window, "src/sync.ts");
    window.rt.update(|app, _| app.show_beside(Tab::Changes));
    window.rt.update(|app, _| app.close_tabs(vec![file("src/sync.ts"), Tab::Changes]));
    window.rt.update(|app, _| app.close_shown());
    window.settle();
    assert!(!panel(&window).open);
    // What the next window reads.
    let kept: crate::memory::Kept =
        serde_json::from_value(serde_json::to_value(window.rt.state.kept()).unwrap()).unwrap();
    assert_eq!(kept.closed_tabs, window.rt.state.closed_tabs);
    // Another thread is open meanwhile.
    let first = window.rt.state.open.unwrap();
    let other = window.rt.state.state.threads.keys().copied().find(|it| *it != first).unwrap();
    window.rt.update(|app, _| app.open(other));
    for (at, shown) in [file("src/queue.ts"), Tab::Changes, file("src/sync.ts")].into_iter().enumerate() {
        reopen(&mut window);
        assert_eq!((panel(&window).shown, panel(&window).tabs.len()), (shown, at + 1));
        assert_eq!(window.rt.state.open, Some(first));
    }
    reopen(&mut window);
    assert_eq!(panel(&window).tabs.len(), 3, "there is nothing left");

    for _ in 0..30 {
        for path in 0..30 {
            window.rt.update(|app, _| app.open_file(&format!("{path}.ts"), None, &mut Tx::default()));
        }
        window.rt.update(|app, _| app.close_tabs(app.panel.tabs.clone()));
    }
    assert_eq!(window.rt.state.closed_tabs.len(), 20);
}

#[test]
fn a_private_page_does_not_come_back() {
    for (profile, comes) in [(None, 1), (Some(Cookies::Incognito), 0)] {
        let mut window = window("browser");
        window.rt.update(move |app, _| {
            let thread = app.open.unwrap();
            app.profiles.extend(profile.map(|it| (thread, it)));
            app.browser.place = app.browser_place();
            app.close_tabs(vec![page("1")]);
        });
        assert_eq!(window.rt.state.closed_tabs.len(), comes);
    }
}

#[test]
fn the_keys_copy_what_stands_beside_the_chat() {
    let clipboard = rune::clipboard::memory();
    let mut window = window("harbor");
    window.rt.use_clipboard(&clipboard);
    let copy = |window: &mut Window| {
        let mods = Mods { cmd: true, shift: true, ..Mods::default() };
        window.rt.key(KeyEvent { key: Key::Command('c'), mods });
        window.settle();
        clipboard.text().map(|it| it.to_string()).unwrap_or_default()
    };
    // The thread itself, as long as nothing else is there.
    assert!(copy(&mut window).contains("Notes typed offline are lost"));

    open(&mut window, "src/sync.ts");
    let path = copy(&mut window);
    assert!(path.ends_with("sync.ts") && path.len() > "src/sync.ts".len(), "{path}");

    // The palette names it, and still has the thread.
    window.command('k');
    window.settle();
    // The word both have in common, which is the first or the last one.
    let both = [texts().copy_file_path, texts().copy_this_thread].map(|it| it.split(' ').collect::<Vec<_>>());
    let word = both[0].iter().find(|it| both[1].contains(it)).unwrap();
    window.press(Key::Text(format!(">{word}")));
    window.settle();
    let has = |part: &str| window.rt.elements().iter().any(|it| it.path.contains(part));
    assert!(has("copy-reference") && has("copy-thread"));
    window.press(Key::Escape);

    window.rt.update(|app, _| {
        app.browser.tabs = vec![told("5173")];
        app.panel.shown = page("5173");
    });
    window.settle();
    assert_eq!(copy(&mut window), "http://localhost:5173/");
}
