//! All branches of a project in its history.

use super::*;
use crate::graph::{Found, Shown};
use crate::way::Board;

fn shown() -> Window {
    let mut window = Window::sized((1280.0, 1000.0), |app| *app = scene("harbor-graph"));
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
    assert!(window.rt.state.history.graph.shown == Shown::All && !window.shows(demo::HISTORY[0].1));
    window.click_text(texts.this_branch);
    window.settle();
    assert!(window.rt.state.history.graph.shown == Shown::This && window.shows(demo::HISTORY[0].1));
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

fn live(name: &str) -> Window {
    let mut window = Window::sized((1280.0, 1000.0), |app| *app = scene(name));
    window.settle();
    window
}

#[test]
fn what_goes_on_now_is_above_what_happened() {
    let texts = texts();
    let window = live("harbor-live");
    for it in [
        &(texts.working_now)(2),
        texts.right_now,
        "Sync edits that were made offline",
        texts.caught_up,
        texts.branch_began,
        texts.pulls_merged,
    ] {
        assert!(window.shows(it), "{it}");
    }
    let top = |key: &str| {
        let all = window.rt.elements();
        all.iter().find(|it| it.path.ends_with(key)).unwrap_or_else(|| panic!("{key}")).rect[1]
    };
    assert!(top("/pull-42") < top("/pull-41") && top("/pull-41") < top("/pull-40"));
    assert!(top("/pull-40") < top("/now") && top("/now") < top("/live-d4a1d4a"));
    // Nobody works and nothing waits.
    let quiet = live("harbor-live-quiet");
    assert!(quiet.shows(texts.nobody_works) && quiet.shows(texts.right_now));
    assert!(!quiet.rt.elements().iter().any(|it| it.path.ends_with("/card/head")));
}

#[test]
fn a_pull_request_unfolds_in_its_place_and_folds_again() {
    let texts = texts();
    let mut window = live("harbor-live-open");
    for it in ["tests/checkout.spec.ts", "+24", texts.open_it, &(texts.commits_count)(2)] {
        assert!(window.shows(it), "{it}");
    }
    let opened = |window: &Window| window.rt.state.history.graph.live.open.as_ref().map(|it| it.number);
    // Another one takes its place, and what is not known yet says nothing.
    window.click_text("Dark mode for the editor");
    window.settle();
    assert_eq!(opened(&window), Some(40));
    let merges = window.rt.elements().iter().any(|it| it.path.ends_with("/acts/merge"));
    assert!(!window.shows("tests/checkout.spec.ts") && !merges);
    window.click("/pull-40/card/head");
    window.settle();
    assert_eq!(opened(&window), None);
}

#[test]
fn merging_from_the_map_asks_once_more() {
    let texts = texts();
    let mut window = live("harbor-live-open");
    window.click("/acts/merge");
    window.settle();
    assert!(window.shows(texts.merge_sure));
    let app = &window.rt.state;
    assert!(app.history.graph.pulls.iter().all(|it| it.number != 41 || it.state == PullState::Open));
}

#[test]
fn everything_on_the_map_has_a_name_and_takes_the_keyboard() {
    let window = live("harbor-live-open");
    let all = window.rt.elements();
    for key in ["/pull-41/card/head", "/live-d4a1d4a"] {
        let it = all.iter().find(|it| it.path.ends_with(key)).unwrap();
        assert!(it.focusable && it.label.as_deref().is_some_and(|it| !it.is_empty()), "{key}");
    }
}

#[test]
fn the_page_of_the_pull_requests_turns_into_a_graph() {
    let texts = texts();
    let mut window = Window::sized((1280.0, 1000.0), |app| *app = scene("harbor-pulls-page"));
    window.settle();
    assert!(!window.rt.state.sees_live());
    window.click_text(texts.as_graph);
    window.settle();
    let app = &window.rt.state;
    assert!(app.sees_live() && app.history_project() == app.pull_graph_project());
    assert!(!window.shows(texts.pulls_reviewing));
    let project = app.history_project().unwrap();
    window.rt.update(|app, _| app.graph_known(project, false, Ok(Found::default())));
    window.settle();
    assert!(window.shows(texts.right_now));
    window.click_text(texts.as_list);
    window.settle();
    assert!(!window.rt.state.sees_live() && window.shows(texts.pulls_reviewing));
}

#[test]
fn a_commit_opens_from_the_graph_of_the_pull_requests() {
    let mut window = Window::sized((1280.0, 2400.0), |app| *app = scene("harbor-pulls-graph"));
    window.settle();
    window.click_text("Limit how often the search is asked");
    window.settle();
    let app = &window.rt.state;
    assert!(app.board.is_none() && app.history.viewing.is_some());
    assert!(window.rt.elements().iter().any(|it| it.path.contains("/commit-page/")));
}

#[test]
fn an_empty_repository_and_one_without_a_forge_are_live_too() {
    let texts = texts();
    let mut window = live("harbor-live-quiet");
    let project = window.rt.state.history_project().unwrap();
    window.rt.update(|app, _| app.graph_known(project, false, Ok(Found::default())));
    window.settle();
    assert!(window.shows(texts.no_history) && window.shows(texts.right_now));
}

#[test]
fn work_that_ended_makes_git_be_asked_again() {
    let mut app = scene("harbor-live");
    let project = app.history_project();
    let here = app.state.threads.values().find(|it| it.project == project).unwrap().id;
    let other = app.state.threads.values().find(|it| it.project != project).unwrap().id;
    app.live_worked(other);
    assert!(!app.history.graph.live.stale);
    app.live_worked(here);
    assert!(app.history.graph.live.stale);
}

#[test]
fn what_the_queue_merges_has_no_button_to_merge_it() {
    use crucible_proto::{MergeQueue, Merging, QueueStep, QueuedPull};
    let texts = texts();
    let mut window = Window::sized((1280.0, 1000.0), |app| *app = scene("harbor-live-open"));
    window.settle();
    // Titles of commits have the word too.
    let number = window.rt.state.history.graph.live.open.as_ref().unwrap().number;
    let merge = format!("{} #{number}", texts.merge);
    assert!(window.names(&merge) && !window.shows(texts.merge_is_queued));
    let project = window.rt.state.history_project().unwrap();
    let queued = QueuedPull {
        number,
        title: String::new(),
        branch: String::new(),
        base: "main".into(),
        head: "c0ffee".into(),
        how: Merging::Squash,
        added: 0,
        removed: 0,
        commits: 1,
        step: QueueStep::Checks,
        since: 0,
        stop: None,
        failure: None,
    };
    let found = MergeQueue { pulls: vec![queued], fresh: false };
    window.rt.update(|app, _| app.hear(crate::link::News::MergeQueue(project, 0, None, Ok(found))));
    window.settle();
    assert!(!window.names(&merge) && window.shows(texts.merge_is_queued));
}
