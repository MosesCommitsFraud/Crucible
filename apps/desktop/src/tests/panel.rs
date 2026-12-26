//! The panel beside the chat and its tabs.

use super::*;
use crate::sure::Doubt;
use crate::tabs::Panel;

fn harbor() -> Window {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor"));
    window.settle();
    window
}

/// With the changes, the files and the browser, of which the files are shown.
fn with_tabs() -> Window {
    let mut window = harbor();
    window.rt.update(|app, _| {
        [Tab::Changes, Tab::Files, Tab::Browser, Tab::Files].into_iter().for_each(|it| app.show_beside(it));
    });
    window.settle();
    window
}

fn tabs(window: &Window) -> &[Tab] {
    &window.rt.state.panel.tabs
}

fn offers(window: &Window, surface: &str) -> bool {
    window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with(&format!("/surfaces/{surface}")))
}

#[test]
fn an_empty_panel_offers_what_there_is_to_open() {
    let mut window = harbor();
    window.click("/header/panels/right-panel");
    window.settle();
    assert!(offers(&window, "files"));
    window.click("/surfaces/files");
    window.settle();
    assert_eq!((window.rt.state.panel.shown, tabs(&window)), (Tab::Files, &[Tab::Files][..]));
    assert!(!offers(&window, "files"));

    // The last tab takes the panel with it, and it begins anew.
    window.click("/files-tab/ends/close");
    window.settle();
    assert!(!window.rt.state.panel.open);
    window.click("/header/panels/right-panel");
    window.settle();
    assert!(offers(&window, "files"));
}

#[test]
fn letters_and_arrows_open_what_an_empty_panel_offers() {
    let mut window = harbor();
    window.rt.update(|app, tx| {
        app.toggle_beside();
        tx.blur();
    });
    window.settle();
    window.press(Key::Text("d".into()));
    assert_eq!(window.rt.state.panel.shown, Tab::Changes);

    // Whoever writes a message goes on with it.
    let mut window = harbor();
    window.rt.update(|app, _| app.toggle_beside());
    window.settle();
    window.click("/composer-field");
    window.press(Key::Text("d".into()));
    assert_eq!(window.rt.state.panel.shown, Tab::New);
    assert!(window.rt.state.draft().text.ends_with('d'));

    // Where nothing is opened by it.
    let [x, y, ..] = window.rect("the empty panel", |it| it.path.ends_with("/new-tab"));
    window.press_at(x + 6.0, y + 6.0);
    for key in [Key::Down, Key::Down, Key::Down, Key::Enter] {
        window.press(key);
    }
    assert_eq!(window.rt.state.panel.shown, Tab::Files);
}

#[test]
fn a_folder_without_a_repository_has_no_changes_to_open() {
    let folder = tempfile::tempdir().unwrap();
    with_daemon(|profile| {
        let mut window = Window::in_project(profile, folder.path());
        window.send("say done");
        window.until(|app| app.thread().is_some() && app.review.lacks_repository());
        window.rt.update(|app, _| app.toggle_beside());
        window.settle();
        assert!(!offers(&window, "changes"));
        window.click("/surfaces/files");
        assert_eq!(window.rt.state.panel.shown, Tab::Files);
    });
}

#[test]
fn every_thread_has_a_panel_of_its_own_that_comes_back() {
    let mut window = with_tabs();
    let first = window.rt.state.open.unwrap();
    let other = window.rt.state.state.threads.keys().copied().find(|it| *it != first).unwrap();
    window.rt.update(|app, _| {
        app.panel.wide = Some(420.0);
        app.open(other);
    });
    assert_eq!(window.rt.state.panel, Panel::default());
    window.rt.update(|app, _| app.show_beside(Tab::Browser));
    let kept = window.rt.state.kept();
    assert_eq!(kept.panels.len(), 2);
    window.rt.update(|app, _| app.open(first));
    let panel = &window.rt.state.panel;
    assert_eq!((panel.shown, panel.tabs.len(), panel.wide), (Tab::Files, 3, Some(420.0)));
    assert_eq!(kept.panels[&first], *panel);
}

#[test]
fn tabs_close_with_the_middle_button_and_from_their_menu() {
    let mut window = with_tabs();
    window.click_secondary("/open-tabs/files-tab");
    window.click("/rows/close-right");
    window.settle();
    assert!(
        !window.rt.elements().iter().any(|it| it.path.ends_with("/rows/close-right")),
        "the menu is gone"
    );
    assert_eq!(tabs(&window), [Tab::Changes, Tab::Files]);
    window.click_secondary("/open-tabs/changes-tab");
    window.click("/rows/close-others");
    window.settle();
    assert_eq!((tabs(&window), window.rt.state.panel.shown), (&[Tab::Changes][..], Tab::Changes));
    window.click_secondary("/open-tabs/changes-tab");
    window.click("/rows/close-all");
    window.settle();
    assert!(tabs(&window).is_empty() && !window.rt.state.panel.open);

    let mut window = with_tabs();
    let [x, y, wide, high] = window.rect("a tab", |it| it.path.ends_with("/open-tabs/browser-tab"));
    window.rt.button_down(x + wide / 2.0, y + high / 2.0, rune::PointerButton::Middle);
    window.rt.button_up(x + wide / 2.0, y + high / 2.0, rune::PointerButton::Middle);
    window.settle();
    assert_eq!((tabs(&window), window.rt.state.panel.shown), (&[Tab::Changes, Tab::Files][..], Tab::Files));
}

#[test]
fn tabs_chosen_together_close_together() {
    let mut window = with_tabs();
    window.click_holding("/open-tabs/browser-tab", Mods::SHIFT);
    window.settle();
    assert_eq!(window.rt.state.panel.shown, Tab::Files, "another one is not shown for it");
    window.click_secondary("/open-tabs/browser-tab");
    assert!(window.shows(texts().close_picked));
    window.press(Key::Escape);
    window.settle();
    window.rt.update(|app, _| app.close_shown());
    assert_eq!((tabs(&window), window.rt.state.panel.shown), (&[Tab::Changes][..], Tab::Changes));
}

#[test]
fn tabs_are_dragged_into_another_order() {
    let mut window = with_tabs();
    window.drag("/open-tabs/browser-tab", "/open-tabs/changes-tab", 0.5);
    // Its middle is not passed yet.
    assert_eq!(tabs(&window), [Tab::Changes, Tab::Browser, Tab::Files]);
    window.hold("/open-tabs/browser-tab");
    let [x, y, wide, high] = window.rect("the last", |it| it.path.ends_with("/open-tabs/files-tab"));
    window.rt.pointer_move(x + wide - 2.0, y + high / 2.0);
    window.frame();
    window.frame();
    window.rt.pointer_up(x + wide - 2.0, y + high / 2.0);
    window.settle();
    assert_eq!(tabs(&window), [Tab::Changes, Tab::Files, Tab::Browser]);
}

#[test]
fn the_panel_takes_the_place_of_the_chat_and_gives_it_back() {
    let mut window = with_tabs();
    let there = |window: &Window, end: &str| window.rt.elements().iter().any(|it| it.path.ends_with(end));
    assert!(there(&window, "/composer-field"));
    window.click("/panels/maximize");
    window.settle();
    assert!(!there(&window, "/composer-field") && there(&window, "/open-tabs/files-tab"));
    window.click("/panels/maximize");
    window.settle();
    assert!(there(&window, "/composer-field"));
}

#[test]
fn the_edge_of_the_panel_makes_it_wider() {
    let mut window = with_tabs();
    let wide = |window: &Window| window.rect("it", |it| it.path.ends_with("/panes/panel"))[2];
    assert_eq!(wide(&window), 540.0);
    let mut pull = |by: f32| {
        let [x, y, ..] = window.rect("the edge", |it| it.path.ends_with("/panel/edge"));
        window.rt.pointer_move(x + 2.0, y + 200.0);
        window.rt.pointer_down(x + 2.0, y + 200.0);
        window.frame();
        window.rt.pointer_move(x + 2.0 - by, y + 200.0);
        window.frame();
        window.rt.pointer_up(x + 2.0 - by, y + 200.0);
        window.settle();
        wide(&window)
    };
    assert_eq!(pull(60.0), 600.0);
    assert_eq!(pull(-900.0), 360.0);
    // The chat keeps its room too.
    let most = pull(2000.0);
    assert!((700.0..=1008.0).contains(&most), "{most}");
    let chat = window.rect("the chat", |it| it.path.ends_with("/panes/chat"));
    assert!(chat[2] >= 360.0, "{chat:?}");
}

#[test]
fn the_arrows_beside_many_tabs_scroll_them() {
    let mut window = Window::sized((1000.0, 700.0), |app| {
        *app = scene("terminal-tabs");
        app.panel.tabs.extend([Tab::Changes, Tab::Files, Tab::Links]);
    });
    window.settle();
    let first = |window: &Window| {
        let tab = |it: &rune::ElementInfo| it.role == "tab" && it.path.contains("/tabs/");
        window.rt.elements().iter().find(|it| tab(it)).unwrap().rect[0]
    };
    let before = first(&window);
    window.click("/arrows/right");
    window.settle();
    assert!(first(&window) < before);
}

#[test]
fn many_terminals_end_together_after_one_question() {
    let mut window = Window::new(|app| {
        *app = scene("terminal-tabs");
        app.settings.sure.terminal = true;
    });
    window.settle();
    let all = tabs(&window).to_vec();
    let of = |it: &Tab| if let Tab::Terminal(id) = it { *id } else { panic!("no terminal") };
    let ids: Vec<_> = all.iter().map(of).collect();
    let first = ids[0];
    window.click_secondary(&format!("/open-tabs/tab-{first}"));
    window.click("/rows/close-all");
    window.settle();
    assert_eq!(window.rt.state.doubt, Some(Doubt::Terminals(ids, all.clone())));
    assert!(window.shows(&texts().close_terminals.replace("{}", "2")));
    window.press(Key::Escape);
    window.settle();
    assert_eq!(tabs(&window), all);
}

#[test]
fn the_changes_of_a_turn_open_by_themselves_if_there_are_enough() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        git(folder.path(), &["init", "--quiet"]);
        std::fs::write(folder.path().join("notes"), "one\n").unwrap();
        git(folder.path(), &["add", "."]);
        git(folder.path(), &["commit", "--quiet", "--message", "first"]);
        let mut window = Window::in_project(profile, folder.path());
        window.rt.state.open_changes_eagerly(true);
        let turn = |window: &mut Window, files: &[&str]| {
            let before = window.rt.state.panel.offered;
            window.send("ask make the thing");
            window.until(|app| !app.state.requests.is_empty());
            files.iter().for_each(|it| std::fs::write(folder.path().join(it), "one\n").unwrap());
            // The pill opens first.
            window.settle();
            window.click("/yes");
            window.until(|app| app.panel.offered != before);
        };
        turn(&mut window, &["a", "b"]);
        assert!(!window.rt.state.panel.open, "two short files are too little");
        turn(&mut window, &["c", "d", "e"]);
        assert!(window.rt.state.panel.open && window.rt.state.panel.shown == Tab::Changes);

        // Who chose something else meanwhile keeps it.
        window.rt.update(|app, _| app.close_beside());
        window.send("ask make the thing");
        window.until(|app| !app.state.requests.is_empty());
        window.rt.update(|app, _| app.show_beside(Tab::Files));
        ["f", "g", "h"].iter().for_each(|it| std::fs::write(folder.path().join(it), "one\n").unwrap());
        let before = window.rt.state.panel.offered;
        window.settle();
        window.click("/yes");
        window.until(|app| app.panel.offered != before);
        assert_eq!(window.rt.state.panel.shown, Tab::Files);
        // It is not offered again to whoever comes back.
        let thread = window.rt.state.open.unwrap();
        window.new_thread();
        window.rt.state.open(thread);
        window.settle();
        assert_eq!(window.rt.state.panel.shown, Tab::Files);
    });
}

#[test]
fn the_panel_is_as_wide_in_every_thread_where_that_is_wanted() {
    let mut app = scene("changes");
    let here = app.open.unwrap();
    let other = *app.state.threads.keys().find(|it| **it != here).unwrap();
    app.panel.wide = Some(420.0);
    app.settings.same_panel = true;
    assert_eq!(app.panel_wide(), None, "that is a width of its own");
    app.panels_wide = Some(700.0);
    app.open(other);
    assert_eq!(app.panel_wide(), Some(700.0));
    app.settings.same_panel = false;
    assert_eq!(app.panel_wide(), None);
    app.open(here);
    assert_eq!(app.panel_wide(), Some(420.0));
}

#[test]
fn the_links_of_the_sidebar_can_go() {
    let mut window = Window::new(|app| *app = scene("settings-notices"));
    let has = |window: &Window, way: &str| {
        window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with(&format!("/ways/{way}")))
    };
    assert!(has(&window, "issues"));
    window.click("/ways/ways-shown-trigger");
    window.settle();
    window.press_on("the line for the issues", |it| {
        it.path.ends_with("/issues") && it.path.contains("ways-shown")
    });
    window.settle();
    assert!(!has(&window, "issues") && has(&window, "pulls") && has(&window, "settings"));
    window.press(Key::Escape);
    window.settle();
    window.click("/list/rows/ways/about/named/reset");
    window.settle();
    assert!(has(&window, "issues"));
}
