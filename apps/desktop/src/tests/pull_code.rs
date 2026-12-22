//! What stands beside the changes of a pull request: what was said about their lines, and which files were seen.

use super::pull::{count, shown};
use super::*;

#[test]
fn discussions_stand_below_their_lines_and_settled_ones_wait_behind_faces() {
    let mut window = shown("harbor-pull-talks-code");
    let card = |window: &Window, id: &str| count(window, &format!("/inline-{id}/around/card"));
    assert_eq!((card(&window, "d1"), card(&window, "d2")), (1, 0));
    // They stand on the line itself, whichever of them it has first.
    window.click("/inline-d1/over/faces");
    window.settle();
    assert_eq!((card(&window, "d1"), card(&window, "d2")), (1, 1));
    window.click("/inline-d1/over/faces");
    window.settle();
    assert_eq!((card(&window, "d1"), card(&window, "d2")), (1, 0));
    // One is answered where it stands.
    window.click("/inline-d1/around/card/rest/reply/to-answer");
    window.settle();
    window.press(Key::Text("Moved.".into()));
    window.settle();
    let answering = window.rt.state.pulls.answering.as_ref();
    assert_eq!(answering.map(|it| (it.0.as_str(), it.1.text.as_str())), Some(("d1", "Moved.")));
    // Folded, only its head is left.
    window.click("/inline-d1/around/card/head/turn");
    window.settle();
    assert_eq!(count(&window, "/inline-d1/around/card/rest"), 0);
}

#[test]
fn discussions_without_a_line_among_the_changes_stand_above_them() {
    let mut window = shown("harbor-pull-talks-code");
    assert!(window.shows(texts().talks_elsewhere));
    assert_eq!((count(&window, "/list/lost-d3"), count(&window, "/list/lost-d1")), (1, 0));
    window.click("/talks-elsewhere/turn");
    window.settle();
    assert_eq!(count(&window, "/list/lost-d3"), 0);
}
