//! A thread goes to another computer when its turn ends.

use crucible_proto::{Blob, Extras, HandoverId, Parcel, Reply};

use super::{Window, scene, texts};
use crate::handing::Step;
use crate::link::News;

fn over(window: &mut Window) {
    window.rt.update(|app, tx| {
        let thread = app.open.unwrap();
        let mut turn = app.state.turns[&thread].clone();
        turn.state = crucible_proto::TurnState::Finished;
        app.state.turns.insert(thread, turn);
        app.hear_in(News::Accounts(app.accounts.clone()), tx);
    });
    window.settle();
}

#[test]
fn a_thread_whose_agent_works_goes_when_the_turn_ends() {
    let texts = texts();
    let mut window = Window::sized((1200.0, 900.0), |app| *app = scene("hand-over-later"));
    window.settle();
    assert!(window.shows(texts.hand_over_later) && window.shows(texts.hand_over_later_detail));
    window.click("/act");
    window.settle();
    assert!(window.rt.state.handing.is_none());
    assert!(window.shows(&texts.goes_when_done.replacen("{}", "server", 1)));
    // Nothing is packed before the user can look at it.
    over(&mut window);
    assert!(matches!(window.rt.state.handing.as_ref().expect("goes on").step, Step::Packing));
    assert!(window.rt.state.handing_later.is_empty());
}

#[test]
fn a_thread_that_was_to_go_stays_when_the_user_says_or_writes_so() {
    let texts = texts();
    let mut window = Window::sized((1200.0, 900.0), |app| *app = scene("hand-over-later"));
    window.settle();
    window.click("/act");
    window.settle();
    window.click("/keep-here");
    window.settle();
    assert!(!window.shows(texts.keep_here));
    window.rt.update(|app, _| app.ask_to_hand_over(app.open.unwrap()));
    window.settle();
    window.click("/act");
    window.settle();
    assert!(window.shows(texts.keep_here));
    window.rt.update(|app, _| {
        app.draft_mut().text = "One more thing".into();
        app.send();
    });
    window.settle();
    assert!(!window.shows(texts.keep_here));
    over(&mut window);
    assert!(window.rt.state.handing.is_none());
}

#[test]
fn a_project_that_is_not_there_can_be_brought_first() {
    let mut window = Window::sized((1200.0, 900.0), |app| *app = scene("hand-over-bring"));
    window.settle();
    let project = window.rt.state.state.threads[&window.rt.state.open.unwrap()].project.unwrap();
    window.click("/bring");
    window.settle();
    assert!(window.rt.state.handing.is_none());
    let placing = window.rt.state.placing.as_ref().expect("asked first");
    assert_eq!(placing.project, project);
    assert_eq!(placing.to.as_deref(), Some("anna@server"));
}

#[test]
fn what_was_packed_for_a_handover_that_was_ended_is_not_taken_for_the_next() {
    let mut window = Window::sized((1200.0, 900.0), |app| *app = scene("hand-over-later"));
    window.settle();
    window.click("/act");
    window.settle();
    over(&mut window);
    let handing = window.rt.state.handing.as_ref().unwrap();
    let thread = handing.thread;
    let parcel = |handover| {
        Reply::Parcel(Box::new(Parcel {
            handover,
            thread,
            title: "Other".into(),
            remote: None,
            branch: None,
            from: None,
            base: String::new(),
            head: String::new(),
            bundle: Blob(Vec::new()),
            patch: Blob(Vec::new()),
            commits: 0,
            files: Vec::new(),
            sum: String::new(),
            story: String::new(),
            model: None,
            effort: None,
            extras: Extras::default(),
        }))
    };
    let (other, own) = (parcel(HandoverId::new()), parcel(handing.id));
    window.rt.update(|app, _| app.handed(Ok(other)));
    assert!(matches!(window.rt.state.handing.as_ref().unwrap().step, Step::Packing));
    window.rt.update(|app, _| app.handed(Ok(own)));
    assert!(matches!(window.rt.state.handing.as_ref().unwrap().step, Step::Checking { .. }));
}
