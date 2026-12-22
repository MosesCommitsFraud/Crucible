//! What stands beside the changes of a pull request, and what is done with it apart from merging it.

use super::pull::{count, shown, viewed};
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

#[test]
fn a_branch_that_lags_says_by_how_much_and_is_brought_up_to_date_in_two_ways() {
    let mut window = shown("harbor-pull-behind");
    let texts = texts();
    assert!(window.shows(&(texts.merge_behind_by)(3).replacen("{base}", "main", 1)));
    assert_eq!((count(&window, "/ways/update"), count(&window, "/ways/update-by-rebase")), (1, 1));
    // Where the server cannot do it, nothing offers it.
    window.rt.update(|app, _| {
        let Some(Ok(detail)) = &mut app.pulls.detail else { panic!("it is there") };
        detail.merge.as_mut().expect("it is open").can_rebase = false;
    });
    window.settle();
    assert_eq!((count(&window, "/ways/update"), count(&window, "/ways/update-by-rebase")), (1, 0));
}

#[test]
fn waiting_runs_are_allowed_by_a_second_press() {
    let mut window = shown("harbor-pull-behind");
    window.rt.update(|app, _| app.pulls.behind = false);
    window.settle();
    assert!(window.shows(texts().allow_runs));
    window.click("/tabs/allow-runs");
    window.settle();
    assert!(window.shows(texts().allow_runs_sure) && window.rt.state.pulls.acting.is_none());
}

#[test]
fn a_merged_pull_request_can_be_taken_back() {
    let mut window = shown("harbor-pull");
    let (project, number) = viewed(&window);
    let act = MergeAct::Merge { how: Merging::Squash, delete: false };
    window.rt.update(|app, _| app.merged_on_page(project, number, act, Ok(())));
    window.settle();
    window.click("/pull-more-trigger");
    window.settle();
    window.click_text(texts().revert_pull);
    window.settle();
    assert!(window.shows(texts().revert_sure));
    window.rt.update(|app, _| app.pull_acted(project, number, &PullAct::Revert, Ok(())));
    window.settle();
    assert!(window.shows(texts().revert_opened));
}

#[test]
fn whether_maintainers_may_push_is_said_and_changed() {
    let mut window = shown("harbor-pull-foreign");
    assert!(window.shows(texts().maintainers_may));
    let (project, number) = viewed(&window);
    window.rt.update(|app, _| app.pull_acted(project, number, &PullAct::Maintainers { may: false }, Ok(())));
    assert_eq!(window.rt.state.pulls.known().map(|it| it.can.maintainers), Some(Some(false)));
}
