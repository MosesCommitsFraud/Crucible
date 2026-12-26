//! All branches of a project in its history.

use super::*;
use crate::graph::Found;
use crate::way::Board;

fn shown() -> Window {
    let mut window = Window::sized((1280.0, 1000.0), |app| *app = scene("harbor-branches"));
    window.settle();
    window
}

fn labelled(window: &Window, words: &str) -> bool {
    window.rt.elements().iter().any(|it| it.label.as_deref().is_some_and(|it| it.contains(words)))
}

#[test]
fn branches_are_shown_with_what_belongs_to_them() {
    let texts = texts();
    let window = shown();
    for it in ["feat/offline-sync", "#42", "#38", "+412", "−38", "↑4 ↓1", "v2.4.0"] {
        assert!(window.shows(it), "{it}");
    }
    // One is older than all commits here.
    assert!(window.shows(&(texts.branches_left_out)(1)));
    assert!(labelled(&window, texts.pull_merged));
}

#[test]
fn a_pull_request_and_a_commit_open_from_the_graph() {
    let mut window = shown();
    window.click_text("Keep edits in a queue");
    window.settle();
    assert!(window.rt.state.history.viewing.as_deref().is_some_and(|it| it.starts_with("d3a1")));
    assert!(window.rt.elements().iter().any(|it| it.path.contains("/commit-page/")));
    let mut window = shown();
    window.click_text("#42");
    window.settle();
    let project = window.rt.state.history_project().unwrap();
    assert_eq!(window.rt.state.board, Some(Board::Pulls));
    assert_eq!(window.rt.state.pulls.viewing, Some((project, 42)));
}

#[test]
fn the_user_chooses_between_one_branch_and_all() {
    let texts = texts();
    let mut window = Window::new(|app| *app = scene("history"));
    window.settle();
    window.click_text(texts.all_branches);
    window.settle();
    assert!(window.rt.state.history.graph.shown && !window.shows(demo::HISTORY[0].1));
    window.click_text(texts.this_branch);
    window.settle();
    assert!(!window.rt.state.history.graph.shown && window.shows(demo::HISTORY[0].1));
}

#[test]
fn an_answer_changes_only_what_it_is_about() {
    let mut window = shown();
    let project = window.rt.state.history_project().unwrap();
    let known = |app: &App| app.history.graph.known.clone().unwrap().unwrap();
    let before = known(&window.rt.state);
    window.rt.update(|app, _| {
        app.graph_known(ProjectId::new(), true, Ok(Found::default()));
        // The lines of a branch that is as it was are still right.
        let mut found = known(app);
        for it in &mut found.branches {
            (it.added, it.removed) = (None, None);
        }
        found.branches[1].tip = "moved".into();
        app.graph_known(project, false, Ok(found));
    });
    let after = known(&window.rt.state);
    assert_eq!(after.branches[1].added, None);
    assert_eq!(after.branches[2], before.branches[2]);
    // What cannot be asked again stays in sight.
    window.rt.update(|app, _| app.graph_known(project, false, Err(crucible_proto::Reason::Unknown.into())));
    assert_eq!(known(&window.rt.state), after);
}
