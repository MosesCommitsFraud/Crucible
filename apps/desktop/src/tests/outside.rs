//! Links to files that are in no project.

use std::fs;

use crucible_kit::{Link, Place};
use crucible_proto::{Reason, Thread};
use rune::ClipboardContent;

use super::{Window, scene, texts, with_daemon};
use crate::tabs::{Panel, Tab};

fn follow(window: &mut Window, path: &str, line: Option<usize>) {
    let link = Link::File(Place { path: path.to_owned(), line });
    window.rt.update(move |app, tx| app.follow_link(link, tx));
    window.settle();
}

fn there(window: &Window, end: &str) -> bool {
    window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with(end))
}

#[test]
fn a_file_outside_the_project_is_shown_and_not_changed() {
    let around = tempfile::tempdir().unwrap();
    let (folder, other) = (around.path().join("project"), around.path().join("Down loads"));
    fs::create_dir_all(folder.join("docs")).unwrap();
    fs::create_dir_all(&other).unwrap();
    fs::write(folder.join("docs/own.md"), "# Own\n").unwrap();
    fs::write(other.join("notes.txt"), "one\ntwo\nthree\n").unwrap();
    fs::write(other.join("large.log"), vec![b'a'; 3 * 1024 * 1024]).unwrap();
    fs::write(other.join("data.sqlite"), [0, 1, 2]).unwrap();
    fs::write(other.join("page.html"), "<h1>Only its text</h1>").unwrap();
    let path = |name: &str| other.join(name).to_string_lossy().into_owned();
    with_daemon(|profile| {
        let mut window = Window::in_project(profile, &folder);
        window.send("say done");
        window.until(|app| app.thread().is_some());

        follow(&mut window, &path("notes.txt"), Some(3));
        window.until(|app| app.files.opened_text() == Some("one\ntwo\nthree\n"));
        window.settle();
        assert!(window.shows(texts().outside_read_only) && window.shows(texts().open_in_editor));
        assert!(there(&window, "/in-folder") && !window.shows(texts().because_no_file));
        // What is typed goes nowhere.
        window.click("/file-text");
        window.rt.paste_content(ClipboardContent::new("no"));
        window.settle();
        assert_eq!(window.rt.state.files.opened_text(), Some("one\ntwo\nthree\n"));

        // Also from the folder of the project, and as an address writes a space.
        for named in ["../Down loads/notes.txt".to_owned(), path("notes.txt").replace(' ', "%20")] {
            window.rt.update(|app, _| app.files.close());
            follow(&mut window, &named, None);
            window.until(|app| app.files.opened_text() == Some("one\ntwo\nthree\n"));
        }

        follow(&mut window, &path("page.html"), None);
        window.until(|app| app.files.opened_text().is_some());
        window.settle();
        assert!(there(&window, "/file-text"), "its scripts do not run");

        for (name, said) in [
            ("large.log", texts().file_large),
            ("data.sqlite", texts().no_preview),
            ("", texts().because_is_folder),
            ("gone.md", texts().because_no_file),
        ] {
            follow(&mut window, &path(name), None);
            window.until_shown(said);
            assert_eq!(there(&window, "/in-folder"), name != "gone.md", "{name}");
        }

        // By its whole path, one of the project is as it always was.
        let own = folder.join("docs/own.md").to_string_lossy().into_owned();
        follow(&mut window, &own, None);
        window.until(|app| app.files.opened_text() == Some("# Own\n"));
        assert_eq!(window.rt.state.files.opened(), Some("docs/own.md"));
        assert!(!window.shows(texts().outside_read_only));
        window.until(|app| app.files.is_folder("docs"));
        follow(&mut window, &folder.join("docs").to_string_lossy(), None);
        assert_eq!(window.rt.state.files.gone_to(), Some("docs"));
    });
}

#[test]
fn nothing_outside_is_brought_from_another_computer() {
    let mut window = Window::new(|app| *app = scene("file-outside-afar"));
    window.settle();
    assert!(window.shows(texts().because_outside_project) && window.shows("/home/user/notes.md"));
    assert!(!window.shows(texts().because_no_file));
    // No program here can open it.
    assert!(!there(&window, "/in-editor") && !there(&window, "/in-folder"));
    for path in ["../notes.md", "~/notes.md"] {
        follow(&mut window, path, None);
        assert!(window.shows(texts().because_outside_project), "{path}");
    }
    let refused = window.rt.state.whose_file("/home/user/notes.md");
    assert_eq!(refused, None);
}

#[test]
fn a_tab_from_the_last_time_reads_nothing_outside() {
    let window = Window::new(|app| *app = scene("file-outside"));
    let app = &window.rt.state;
    let open: Thread = app.thread().unwrap().clone();
    let mut kept = app.kept();
    let outside = |it: &Tab| matches!(it, Tab::File(name) if crucible_files::is_outside(name.text()));
    assert!(kept.panels[&open.id].tabs.iter().any(outside));
    kept.panels.values_mut().for_each(Panel::leave_outside);
    let left = &kept.panels[&open.id];
    assert!(!left.tabs.iter().any(outside) && !outside(&left.shown) && !left.tabs.is_empty());
}

#[test]
fn a_link_that_leads_out_of_the_project_says_so() {
    let mut window = Window::new(|app| *app = scene("file"));
    window.settle();
    window.rt.update(|app, _| {
        app.files.read("src/log/writer.rs", Err(Reason::OutsideProject.into()));
    });
    window.settle();
    assert!(window.shows(texts().because_outside_project) && there(&window, "/in-editor"));
}
