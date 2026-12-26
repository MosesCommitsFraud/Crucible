//! Adding a project in the palette, and finding a file there.

use crucible_proto::HostKind;
use rune::Key;

use super::{Window, scene, texts, with_daemon};
use crate::app::App;
use crate::palette::View;

#[test]
fn a_folder_is_written_and_added_or_made() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        for name in ["apple", "apply", "other"] {
            std::fs::create_dir(folder.path().join(name)).unwrap();
        }
        let begins = format!("{}{}", folder.path().display(), std::path::MAIN_SEPARATOR);
        let on = |app: &App, name: &str| {
            app.project().and_then(|it| app.state.projects.get(&it)).is_some_and(|it| it.name == name)
        };
        let write = |window: &mut Window, name: &str| {
            window.command('k');
            window.settle();
            window.press(Key::Text(format!("{begins}{name}")));
            window.until(|app| app.palette.as_ref().is_some_and(|it| !it.is_reading()));
            window.settle();
        };
        let mut window = Window::connected(profile);
        // A path needs no command. Only what goes on like it is listed, and nothing of it is chosen yet.
        write(&mut window, "app");
        assert!(window.shows("apple") && window.shows("apply") && !window.shows("other"));
        assert!(window.shows(texts().create_and_add));
        // Two of them go on like this, and then only one does.
        window.press(Key::Tab);
        assert!(window.rt.state.palette.as_ref().unwrap().search.text.ends_with("app"));
        window.press(Key::Text("le".into()));
        window.press(Key::Tab);
        window.until(|app| app.palette.as_ref().is_some_and(|it| !it.is_reading()));
        window.settle();
        assert!(!window.shows(texts().create_and_add) && window.shows(texts().add));
        window.press(Key::Enter);
        window.until(|app| on(app, "apple") && app.palette.is_none());

        write(&mut window, "fresh");
        assert!(window.shows(texts().create_and_add));
        window.press(Key::Enter);
        let made = folder.path().join("fresh/.git");
        window.until(|_| made.is_dir());
    });
}

#[test]
fn the_way_back_leads_through_the_lists() {
    let mut window = Window::new(|app| *app = scene("harbor-add-copy"));
    window.settle();
    assert!(window.shows(texts().create_and_clone) && window.shows("harbor-api"));
    window.press(Key::Escape);
    window.settle();
    // The address is still there.
    assert!(window.shows(texts().go_on));
    assert!(window.rt.state.palette.as_ref().unwrap().search.text.ends_with("docs.git"));
    window.press(Key::Escape);
    window.press(Key::Escape);
    assert!(window.rt.state.palette.is_none());
}

#[test]
fn going_back_leaves_the_computer_that_was_chosen() {
    let mut window = Window::new(|app| *app = scene("harbor"));
    window.rt.update(|app, tx| {
        app.open_palette(Some(View::Machines), tx);
        app.add_on(Some("anna@server".into()), tx);
    });
    window.settle();
    assert!(window.rt.state.palette.as_ref().unwrap().adding.machine.is_some());
    window.press(Key::Escape);
    window.settle();
    let palette = window.rt.state.palette.as_ref().unwrap();
    assert!(palette.view() == Some(View::Machines) && palette.adding.machine.is_none());
}

#[test]
fn every_server_the_user_offers_has_its_short_names() {
    let mut window = Window::new(|app| {
        *app = scene("harbor-add-project");
        app.state.repos.offered.insert(HostKind::Gitlab, true);
    });
    window.settle();
    let of = |name: &str| texts().host_repository.replace("{}", name);
    assert!(window.shows(&of("GitHub")));
    window.press(Key::Text("gitlab".into()));
    window.settle();
    window.press(Key::Enter);
    window.settle();
    assert!(window.shows(&texts().clone_host_first.replace("{hint}", "group/project")));
    window.press(Key::Text("team/inner/tool".into()));
    window.press(Key::Enter);
    window.settle();
    assert!(window.shows("https://gitlab.com/team/inner/tool.git"));
}

#[test]
fn a_file_is_found_by_its_letters_and_opened() {
    let mut window = Window::new(|app| *app = scene("harbor-go-to-file"));
    window.settle();
    assert!(window.rt.state.palette.is_some() && !window.shows("package.json"));
    window.command('a');
    window.press(Key::Text("qts".into()));
    window.settle();
    window.press(Key::Enter);
    window.settle();
    let app = &window.rt.state;
    assert!(app.palette.is_none() && app.panel.shown.is_files());
    assert_eq!(app.files.opened(), Some("src/queue.ts"));
    // It was opened alone, so it closes at once.
    window.command('p');
    assert!(window.rt.state.palette.is_some());
    window.press(Key::Escape);
    assert!(window.rt.state.palette.is_none());
}
