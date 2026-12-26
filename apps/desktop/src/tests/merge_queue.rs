//! Pull requests that are merged one after another.

use crucible_proto::{MergeQueue, PullState, QueueAct, QueueStep};

use super::*;
use crate::link::News;
use crate::way::Board;

fn shown(name: &'static str, wide: f32) -> Window {
    let mut window = Window::sized((wide, 900.0), move |app| *app = scene(name));
    window.settle();
    window
}

fn harbor(window: &Window) -> ProjectId {
    window.rt.state.state.projects.values().find(|it| it.name == "harbor").unwrap().id
}

fn queue(window: &Window) -> MergeQueue {
    window.rt.state.merges.of(harbor(window)).unwrap().clone()
}

#[test]
fn the_queue_says_how_far_it_is() {
    let texts = texts();
    for wide in [1280.0, 780.0] {
        let window = shown("harbor-merge-queue", wide);
        let at = texts.queue_at.replacen("{}", "2", 1).replacen("{}", "3", 1);
        for it in [texts.merge_queue, &at, texts.queue_checks, texts.pulls_merged, "fix/flaky-checkout-test"]
        {
            assert!(window.shows(it), "{it} at {wide}");
        }
        assert!(!window.shows(texts.queue_go_on));
    }
}

#[test]
fn a_stopped_one_says_why_and_what_helps() {
    let texts = texts();
    let window = shown("harbor-merge-queue-stopped", 1280.0);
    let at = texts.queue_stopped_at.replacen("{}", "2", 1).replacen("{}", "3", 1);
    let why = texts.pull_conflicts.replacen("{}", "main", 1);
    for it in [&*at, &*why, texts.resolve_conflicts, texts.queue_go_on] {
        assert!(window.shows(it), "{it}");
    }
}

#[test]
fn what_the_queue_merged_is_merged_in_the_list_too() {
    let mut window = shown("harbor-merge-queue", 1280.0);
    let project = harbor(&window);
    let mut found = queue(&window);
    found.pulls[1].step = QueueStep::Merged;
    window.rt.update(|app, _| app.hear(News::MergeQueue(project, 0, None, Ok(found))));
    assert_eq!(window.rt.state.pull_list.pull(project, 41).unwrap().state, PullState::Merged);
    assert_eq!(window.rt.state.pull_list.pull(project, 38).unwrap().state, PullState::Open);
    assert!(window.rt.state.merges.waiting((project, 41)).is_none());
}

#[test]
fn an_answer_from_before_the_last_change_is_left_out() {
    let mut window = shown("harbor-merge-queue", 1280.0);
    let project = harbor(&window);
    let before = queue(&window);
    let act = QueueAct::Clear;
    window.rt.update(|app, _| {
        app.hear(News::MergeQueue(project, 7, Some(act.clone()), Ok(MergeQueue::default())));
        app.hear(News::MergeQueue(project, 0, None, Err(crucible_proto::Reason::Unknown.into())));
    });
    assert_eq!(queue(&window), before);
    assert!(window.rt.state.problem.is_none(), "nobody did anything");
}

#[test]
fn a_line_of_the_queue_opens_its_pull_request() {
    let mut window = shown("harbor-merge-queue", 1280.0);
    let project = harbor(&window);
    window.click(&format!("/merge-queue-{project}/inside/body/list/queued-38/whole/face"));
    window.settle();
    assert_eq!(window.rt.state.board, Some(Board::Pulls));
    assert_eq!(window.rt.state.pulls.viewing, Some((project, 38)));
}

#[test]
fn whoever_is_queued_does_not_wait_for_the_user() {
    let texts = texts();
    let into = texts.ready_to_merge_into.replacen("{}", "main", 1);
    assert!(!shown("harbor-merge-queue", 1280.0).shows(&into));
    // Once it is stopped, somebody has to look after it.
    assert!(shown("harbor-merge-queue-stopped", 1280.0).shows(&into));
}
