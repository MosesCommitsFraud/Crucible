//! What agents finished and nobody reviewed yet.

use super::*;
use crate::reviews::{Weight, ready};

fn window() -> Window {
    let mut window = Window::sized((1280.0, 820.0), |app| *app = scene("harbor-reviews"));
    window.settle();
    window
}

fn lines(window: &Window) -> Vec<String> {
    let all = window.rt.elements().into_iter().filter(|it| !it.exiting && it.path.contains("/reviews-page/"));
    all.filter_map(|it| it.path.strip_suffix("/words/head/title").map(str::to_owned)).collect()
}

#[test]
fn a_reviewed_thread_leaves_the_page_until_its_next_turn() {
    let mut window = window();
    let before = lines(&window);
    assert!(before.len() > 1 && before.len() == ready(&window.rt.state).len(), "{before:?}");

    window.press_on("the check", |it| {
        it.path.starts_with(&before[0]) && it.label.as_deref() == Some(texts().mark_reviewed)
    });
    window.settle();
    assert_eq!(lines(&window), before[1..]);

    // It is kept, and something new brings the thread back.
    let (thread, turn) = window.rt.state.list.reviewed.iter().next().map(|it| (*it.0, *it.1)).unwrap();
    assert_eq!(window.rt.state.kept().reviewed.get(&thread), Some(&turn));
    window.rt.update(|app, _| {
        let new = crucible_proto::TurnId::new();
        app.state.turns.get_mut(&thread).unwrap().id = new;
        app.reviews_weighed(thread, new, Some(Weight { files: 1, added: 2, removed: 0 }));
    });
    window.settle();
    assert_eq!(lines(&window).len(), before.len());
}

#[test]
fn the_sign_is_there_while_something_waits() {
    let mut window = Window::sized((1280.0, 820.0), |app| *app = scene("harbor"));
    window.settle();
    window.click("/ways/reviews");
    window.settle();
    assert_eq!(window.rt.state.board, Some(crate::way::Board::Reviews));

    window.rt.update(|app, _| {
        app.leave_board();
        app.list.reviewed = app.state.turns.iter().map(|(thread, turn)| (*thread, turn.id)).collect();
    });
    window.settle();
    assert!(!window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with("/ways/reviews")));
}

#[test]
fn what_changed_nothing_is_nothing_to_review() {
    let mut window = window();
    window.rt.update(|app, _| {
        let turns: Vec<_> = app.state.turns.iter().map(|(thread, turn)| (*thread, turn.id)).collect();
        for (thread, turn) in turns {
            app.reviews_weighed(thread, turn, Some(Weight::default()));
        }
    });
    window.settle();
    let app = &window.rt.state;
    let pulls = app.state.threads.values().filter(|it| app.pull_of(it).is_some()).count();
    assert!(lines(&window).len() <= pulls);
}

#[test]
fn a_line_opens_the_thread_with_its_changes() {
    let mut window = window();
    let first = lines(&window).remove(0);
    window.press_on("the line", |it| it.path == first);
    window.settle();
    let app = &window.rt.state;
    assert!(app.board.is_none() && first.ends_with(&app.open.unwrap().to_string()));
}
