//! Files as they read: what they name, and what is said of those that cannot be read.

use rune::ElementInfo;

use super::{Window, scene, texts};

fn labelled(window: &Window, name: &str) -> bool {
    window.rt.elements().iter().any(|it| !it.exiting && it.label.as_deref() == Some(name))
}

#[test]
fn a_text_shows_its_pictures_and_its_boxes_are_checked_in_the_file() {
    let mut window = Window::new(|app| *app = scene("file-markdown"));
    window.settle();
    assert!(window.shows("Still to do") && !window.shows("status: draft"));
    assert!(labelled(&window, &texts().preview_named.replacen("{}", "How the parts fit together", 1)));
    let named = |it: &ElementInfo| it.label.as_deref().is_some_and(|it| it.contains("Rotate by size"));
    window.press_on("an empty box", |it| it.role == "checkbox" && named(it));
    window.settle();
    let files = &window.rt.state.files;
    assert!(files.opened_text().unwrap().contains("- [x] Rotate by size\n- [ ] Say when"));
    assert!(files.is_edited());
}

#[test]
fn a_link_in_a_text_opens_the_file_it_names() {
    let mut window = Window::new(|app| *app = scene("file-markdown"));
    window.settle();
    window.press_on("the link", |it| it.role == "link" && it.label.as_deref() == Some("client"));
    window.settle();
    assert_eq!(window.rt.state.files.opened(), Some("src/net/client.rs"));
}

#[test]
fn a_drawing_is_a_picture_and_a_text() {
    let mut window = Window::new(|app| *app = scene("file-drawing"));
    window.settle();
    assert!(window.shows("320 × 160") && labelled(&window, texts().show_source));
    window.click("/file-bar/rendered");
    window.settle();
    assert!(!window.shows("320 × 160") && labelled(&window, texts().show_picture));
}

#[test]
fn a_drawing_goes_to_an_agent_as_a_file() {
    let mut window = Window::new(|app| *app = scene("file-drawing"));
    window.settle();
    window.click("/picture");
    window.settle();
    window.click("/add-it");
    window.settle();
    let sent = window.rt.state.attached();
    assert!(sent.len() == 1 && sent[0].name.ends_with("parts.svg") && !sent[0].image);
}

#[test]
fn a_file_that_is_gone_says_where_it_was_looked_for() {
    let mut window = Window::new(|app| *app = scene("file-gone"));
    window.settle();
    assert!(window.shows(texts().because_no_file) && window.shows("crucible/docs/gone.md"));
    assert!(window.shows(texts().folder_tried.split("{}").last().unwrap()));
}

#[test]
fn a_list_that_failed_says_so_until_there_is_one() {
    let mut window = Window::new(|app| *app = scene("files-unlisted"));
    window.settle();
    let again = texts().press_to_retry.replacen("{}", texts().because_no_folder, 1);
    assert!(window.shows(&again) && window.shows("README.md"));
    window.click("/unlisted");
    window.rt.update(|app, _| {
        let paths = vec!["one.md".to_owned()];
        app.files.list(crucible_proto::Files { paths, cut: false });
    });
    window.settle();
    assert!(!window.shows(&again) && window.shows("one.md"));
}
