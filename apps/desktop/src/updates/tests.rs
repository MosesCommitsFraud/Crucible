use super::*;

/// With an update at `shown`, as if a thread had just begun with it.
fn app(shown: Shown) -> App {
    let mut app = App::new();
    app.updates = Updates::still(shown);
    app.updates.number = 7;
    app
}

#[test]
fn what_a_thread_says_leads_from_looking_to_a_file() {
    let mut app = app(Shown::Offered);
    let offer = app.updates.offer().cloned();
    app.updates.stage = Stage::Looking;
    app.update_heard(6, Step::Found(Ok(None)));
    assert_eq!(app.updates.stage, Stage::Looking, "that belonged to an earlier one");
    app.update_heard(7, Step::Found(Ok(offer.clone())));
    let offer = offer.unwrap();
    assert_eq!(app.updates.stage, Stage::Offered(offer.clone()));
    app.updates.stage = Stage::Loading(offer.clone(), 0);
    app.update_heard(7, Step::Came(40));
    assert_eq!(app.updates.stage, Stage::Loading(offer.clone(), 40));
    app.update_heard(7, Step::Loaded(Ok("file".into())));
    assert_eq!(app.updates.stage, Stage::Loaded(offer, "file".into()));
    assert_eq!(app.problem, None);
}

#[test]
fn a_failure_is_said_only_if_the_user_asked_and_can_be_tried_again() {
    let mut app = app(Shown::Loading);
    app.update_heard(7, Step::Loaded(Err("no space".into())));
    assert!(matches!(app.updates.stage, Stage::Offered(_)));
    assert_eq!(app.updates.broken, Some(Broken::Loading));
    assert!(app.problem.take().unwrap().message.ends_with("no space"));
    for wanted in [false, true] {
        app.updates.stage = Stage::Looking;
        app.updates.wanted = wanted;
        app.update_heard(7, Step::Found(Err("no network".into())));
        assert_eq!((app.updates.stage.clone(), app.problem.take().is_some()), (Stage::Idle, wanted));
    }
}

#[test]
fn a_file_that_is_not_there_does_not_end_the_window() {
    let mut app = app(Shown::Loaded);
    app.updates.asked = true;
    let mut rt = rune::Runtime::new(app, |_, _| rune::row(), (100.0, 100.0), rune::Env::new(true, 1.0));
    rt.update(|app, tx| app.install_update(tx));
    assert!(!rt.state.updates.asked && rt.state.problem.is_some());
    assert_eq!(rt.state.updates.broken, Some(Broken::Installing));
}

#[test]
fn another_track_starts_from_the_beginning() {
    let mut app = app(Shown::Loaded);
    app.follow_track(Track::Stable);
    assert!(app.updates.offer().is_some(), "it is the same one");
    app.follow_track(Track::Preview);
    assert_eq!((app.settings.track, app.updates.offer()), (Track::Preview, None));
}

#[test]
fn a_build_of_a_developer_is_left_alone() {
    let mut app = App::new();
    app.await_updates(Path::new("nowhere"), Arc::new(|_, _| ()));
    assert!(!app.updates.on());
}
