//! Files as they read: what they name, and what is said of those that cannot be read.

use super::{Window, scene, texts};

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
