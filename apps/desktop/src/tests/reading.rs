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
    // The box is small, so its whole line does it as well.
    let line = |it: &ElementInfo| it.role == "listitem" && it.path.ends_with("/i2");
    let [x, y, wide, high] = window.rect("the last line", line);
    window.press_at(x + wide - 4.0, y + high / 2.0);
    window.settle();
    let text = window.rt.state.files.opened_text().unwrap();
    assert!(text.contains("- [x] Rotate by size\n- [x] Say when"), "{text}");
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
    // The large view reads it once more, and offers this when it is there.
    window.wait("the button", |it| {
        it.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with("/add-it"))
    });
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

#[test]
fn a_picture_grows_under_the_pointer_with_ctrl_and_the_wheel() {
    let mut window = Window::new(|app| *app = scene("file-drawing"));
    window.settle();
    let whole = |window: &Window| window.rect("the picture", |it| it.path.ends_with("/picture"));
    let before = whole(&window);
    let (x, y) = (before[0] + 120.0, before[1] + 20.0);
    window.rt.pointer_move(x, y);
    // Notches of the wheel, each larger by a fifth.
    assert!(window.rt.pinch_wheel(x, y, 40.0, Some(6.0)));
    window.settle();
    let after = whole(&window);
    let grown = after[2] / before[2];
    assert!((grown - 1.2_f32.powi(6)).abs() < 0.01, "{grown}");
    // It is still not as high as its room, so it only stays in place across.
    let on = (x - after[0]) / grown;
    assert!((on - 120.0).abs() < 1.0, "{on}");
}

#[test]
fn a_file_is_dragged_from_the_tree_into_the_message() {
    let mut window = Window::new(|app| *app = scene("file-gone"));
    window.settle();
    let file = |it: &ElementInfo| it.role == "treeitem" && it.label.as_deref() == Some("README.md");
    let path = window.rt.elements().into_iter().find(|it| !it.exiting && file(it)).unwrap().path;
    window.hold(&path);
    window.drop_and("/composer", 0.5, |window| assert!(window.rt.state.mentioning));
    assert_eq!(window.rt.state.written_text(), "@README.md ");
    assert!(!window.rt.state.mentioning && window.rt.state.files.opened() == Some("docs/gone.md"));
}
