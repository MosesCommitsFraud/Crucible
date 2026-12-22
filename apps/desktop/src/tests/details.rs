//! The card with what there is to know about a thread.

use rune::PointerPress;

use super::*;
use crate::commit::Onward;
use crucible_proto::Reason;

#[test]
fn the_card_shows_what_was_chosen_and_goes_back_to_the_usual() {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor"));
    let there = |window: &Window, part: &str| {
        window.rt.elements().iter().any(|it| it.path.ends_with(&format!("/sections/{part}")))
    };
    assert!(there(&window, "place") && there(&window, "git") && !there(&window, "context"));
    window.rt.update(|app, _| app.details.choose(PointerPress { x: 1200.0, y: 100.0 }));
    window.settle();
    window.click("/group0/context");
    window.settle();
    // The menu stays open for more.
    assert!(there(&window, "context"));
    for part in ["environment", "openin", "scripts"] {
        window.click(&format!("/group0/{part}"));
        window.settle();
    }
    assert!(!there(&window, "place") && there(&window, "git"));
    window.click("/rows/usual");
    window.settle();
    assert!(there(&window, "place") && !there(&window, "context"));
    assert!(window.rt.state.settings.details.is_usual());
}

#[test]
fn only_what_differs_from_the_usual_is_kept() {
    let mut settings = Settings::default();
    assert!(!serde_json::to_string(&settings).unwrap().contains("details"));
    settings.details.set(Detail::Tasks, true);
    settings.details.set(Detail::Branch, false);
    settings.details.set(Detail::Changes, true);
    let kept = serde_json::to_value(settings).unwrap();
    assert_eq!(kept["details"], serde_json::json!({ "branch": false, "tasks": true }));
    assert_eq!(serde_json::from_value::<Settings>(kept).unwrap().details, settings.details);
}

#[test]
fn the_card_is_there_while_a_new_thread_is_written() {
    let card = |window: &Window| window.rt.elements().iter().any(|it| it.path.ends_with("/info-side/info"));
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor-new"));
    assert!(card(&window));
    window.rt.update(|app, _| app.toggle_info());
    window.settle();
    assert!(!card(&window));
    // That is not about the threads that are open already.
    let thread = *window.rt.state.state.threads.keys().next().unwrap();
    window.rt.update(|app, _| app.open(thread));
    window.settle();
    assert!(card(&window));
}

#[test]
fn choosing_a_program_for_folders_opens_nothing() {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("info"));
    window.click("/open-with-trigger");
    window.settle();
    window.click("/rows/code");
    window.settle();
    assert_eq!(window.rt.state.settings.editor, Some(EditorKind::Code));
    assert_eq!(window.rt.state.opens_in(), EditorKind::Code);
    // The one of the system is always there.
    window.rt.update(|app, _| app.editors.clear());
    assert_eq!(window.rt.state.opens_in(), EditorKind::Folder);
}

#[test]
fn a_commit_on_the_way_to_a_pull_request_goes_on_to_its_form() {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor"));
    window.click("/git/main");
    window.settle();
    let app = &window.rt.state;
    let (thread, leaving) = (app.open.unwrap(), app.leaving.as_ref().unwrap());
    assert!(leaving.message.is_some() && leaving.onward == Onward::Open);
    assert!(window.shows(texts().commit_push_pull));
    let title = Commit { id: "2".into(), title: "Keep a queue".into(), credits_agent: false };
    let found = Outgoing { uncommitted: false, beyond: vec![title], ..leaving.found.clone() };

    // One that fails leaves it at that.
    let mut failed = Window::sized((1440.0, 900.0), |app| *app = scene("harbor"));
    failed.click("/git/main");
    failed.settle();
    let other = failed.rt.state.open.unwrap();
    failed.rt.update(|app, tx| app.hear_in(News::Left(other, Err(Reason::Unknown.into())), tx));
    assert_eq!(failed.rt.state.leaving.as_ref().unwrap().onward, Onward::Stay);

    window.rt.update(|app, tx| app.hear_in(News::Left(thread, Ok(Some(found))), tx));
    let leaving = window.rt.state.leaving.as_ref().unwrap();
    assert_eq!(leaving.onward, Onward::Stay);
    assert_eq!(leaving.pull.as_ref().map(|it| it.title.text.as_str()), Some("Keep a queue"));
}

#[test]
fn the_list_of_tasks_says_only_the_current_one_until_it_is_unfolded() {
    let mut window = Window::sized((1440.0, 900.0), |app| {
        *app = scene("info");
        app.settings.details.set(Detail::Tasks, true);
    });
    let lines = |window: &Window| {
        window
            .rt
            .elements()
            .iter()
            .filter(|it| it.path.contains("/tasks/list/") && it.path.ends_with("/text"))
            .count()
    };
    assert_eq!(lines(&window), 1);
    window.click("/tasks/heading/fold");
    window.settle();
    assert_eq!(lines(&window), 4);
}

#[test]
fn a_computer_is_asked_how_busy_it_is_only_while_that_is_shown() {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor"));
    let ask = |window: &mut Window, now| {
        window.rt.update(|app, tx| app.recall_load(now, tx));
        window.rt.state.details.load_at
    };
    let before = window.rt.state.details.load_at;
    assert_eq!(ask(&mut window, 1_000), before);
    window.rt.state.settings.details.set(Detail::MachineLoad, true);
    assert_eq!(ask(&mut window, 100_000), Some(100_000));
    assert_eq!(ask(&mut window, 104_000), Some(100_000));
    assert_eq!(ask(&mut window, 105_000), Some(105_000));
}
