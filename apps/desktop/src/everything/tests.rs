use crucible_client::ssh::Trouble;
use crucible_client::{Profile, Update};
use crucible_proto::{Failure, Reason};
use rune::{Env, Runtime};

use super::plan::{Part, Plan};
use super::run::Step;
use super::*;
use crate::daemon::OWN;
use crate::environments::renew::Renewal;
use crate::link::{Link, News};
use crate::updates::{Shown, Updates};

const SERVER: &str = "anna@server";

fn scene(name: &str) -> App {
    let mut app = App::new();
    crate::demo::SCENES.iter().find(|it| it.0 == name).unwrap().1(&mut app);
    app
}

fn plan(app: &App) -> Plan {
    app.plan(&crucible_kit::ENGLISH)
}

fn server() -> Home {
    Some(SERVER.into())
}

/// Goes on as the window does, `later` milliseconds after now.
fn go_on(app: App, later: Time) -> App {
    let now = (app.clock)() + later;
    let mut rt = Runtime::new(app, |_, _| rune::row(), (100.0, 100.0), Env::new(true, 1.0));
    rt.update(|app, tx| {
        app.keep_everything(now, tx);
    });
    rt.state
}

fn step(app: &App, home: &Home) -> Option<Step> {
    let run = app.everything.run.as_ref()?;
    let machine = run.machines.iter().find(|it| it.home == *home)?;
    let other = home.as_deref().and_then(|it| app.others.get(it));
    Some(machine.step(other.and_then(|it| it.renewal.as_ref())))
}

fn met(app: &mut App, version: &str) {
    let met = Update::Met { version: version.into(), built: None };
    app.hear(News::Other(SERVER.into(), Box::new(met)));
}

fn told(app: &App) -> usize {
    app.toasts.entries().len()
}

#[test]
fn the_plan_names_every_computer_and_why_something_is_left_out() {
    let app = scene("everything");
    let plan = plan(&app);
    let [here, server, laptop] = plan.rows.as_slice() else { panic!("{:?}", plan.rows) };
    assert_eq!((here.part, here.programs.len()), (Some(Part::App), 1));
    assert_eq!(here.skipped, ["OpenCode: run `brew upgrade opencode` there"]);
    // The new daemon only comes with the new version of this app.
    assert_eq!((server.part, server.programs.len()), (Some(Part::DaemonAfter), 1));
    assert_eq!(server.breaks, (1, 0), "an agent works there");
    assert!(!laptop.updates() && laptop.skipped == ["not connected"]);
    assert_eq!(plan.summary(&crucible_kit::ENGLISH), "Update this app, 1 computer, and 2 providers");
}

#[test]
fn a_program_that_a_thread_works_with_is_left_out() {
    let mut app = scene("everything");
    for it in app.state.threads.values_mut() {
        it.account = "codex".into();
    }
    let plan = plan(&app);
    let server = plan.rows.iter().find(|it| it.home.is_some()).unwrap();
    assert!(server.programs.is_empty() && server.skipped == ["Codex works right now"]);
}

#[test]
fn this_app_alone_is_no_reason_for_the_dialog() {
    let mut app = App::new();
    app.connection = Connection::Connected;
    app.updates = Updates::still(Shown::Offered);
    let plan = plan(&app);
    assert!(plan.app.is_some() && !plan.is_shared());
}

#[test]
fn daemons_are_replaced_after_the_programs_and_the_end_is_told() {
    let mut app = scene("everything");
    app.updates = Updates::default();
    app.update_everything();
    app = go_on(app, 0);
    assert_eq!(step(&app, &server()), Some(Step::Programs));
    app.program_installed(&server(), "codex", None);
    app = go_on(app, 0);
    assert_eq!(step(&app, &server()), Some(Step::Loading));
    app.hear(News::Renewed(SERVER.into(), Ok(())));
    assert_eq!(step(&app, &server()), Some(Step::Restarting));
    let gone = Update::Disconnected { reason: "gone".into() };
    app.hear(News::Other(SERVER.into(), Box::new(gone)));
    met(&mut app, OWN);
    assert_eq!(app.others.get(SERVER).unwrap().renewal, None);
    assert_eq!(told(&app), 0, "all is told at once");
    // The program here still goes on.
    app = go_on(app, 0);
    assert_eq!(step(&app, &server()), Some(Step::Done));
    app.program_installed(&None, "codex", None);
    app = go_on(app, 0);
    assert_eq!(app.everything.run, None);
    assert_eq!(told(&app), 1);
}

#[test]
fn what_did_not_work_stays_until_it_was_seen() {
    let mut app = scene("everything-copying");
    app = go_on(app, 0);
    app.hear(News::Renewed(SERVER.into(), Err(Some(Trouble::Denied))));
    app = go_on(app, 0);
    assert_eq!(step(&app, &server()), Some(Step::Failed));
    app = go_on(app, 1_000);
    assert_eq!(told(&app), 1, "it is told once");
    // Another try asks again.
    app.retry_everything();
    assert!(app.everything.run.is_none() && app.everything.asked);
    assert_eq!(app.others.get(SERVER).unwrap().renewal, None);
}

#[test]
fn more_than_the_user_was_told_is_not_interrupted() {
    let mut app = scene("everything-copying");
    let busy = scene("everything");
    app.state = busy.state;
    app.others.homes = busy.others.homes;
    app = go_on(app, 0);
    assert_eq!(step(&app, &server()), Some(Step::Failed));
    assert_eq!(app.others.get(SERVER).unwrap().renewal, None);
}

#[test]
fn a_program_that_is_refused_outside_of_a_run_is_a_problem() {
    let mut app = scene("everything");
    let refused = || Some(Failure::from(Reason::AgentWorks));
    app.program_installed(&None, "codex", refused());
    assert!(app.problem.take().is_some());
    app.update_everything();
    app.program_installed(&None, "codex", refused());
    assert!(app.problem.is_none());
    assert!(app.everything.run.as_ref().unwrap().machines[0].failures().next().is_some());
}

#[test]
fn this_app_starts_anew_after_a_while_unless_the_user_wants_it_later() {
    let mut app = go_on(scene("everything-countdown"), 0);
    let run = app.everything.run.as_ref().unwrap();
    assert!(run.restart.is_some() && step(&app, &server()) == Some(Step::Waits));
    app = go_on(app, 4_000);
    assert_eq!(app.updates.broken, None);
    app.postpone_restart();
    // The daemon that is here now is newer than the one there, too.
    let run = app.everything.run.as_ref().unwrap();
    assert_eq!((&run.version, run.restart), (&None, None));
    app = go_on(app, 10_000);
    assert!(app.updates.broken.is_none() && app.updates.offer().is_some());
    assert_eq!(step(&app, &server()), Some(Step::Loading));
}

#[test]
fn a_start_that_does_not_work_leaves_nothing_for_the_next_window() {
    let app = go_on(scene("everything-countdown"), 0);
    // There is no file in a picture.
    let app = go_on(app, 6_000);
    assert!(app.problem.is_some() && app.everything.kept.is_none());
    assert_eq!(app.everything.run.as_ref().unwrap().version, None);
}

fn kept(version: &str, at: Time) -> Kept {
    let kept = serde_json::json!({
        "at": at, "version": version, "machines": [[SERVER, 1]], "programs": 2, "failures": [],
    });
    serde_json::from_value(kept).unwrap()
}

#[test]
fn the_next_window_brings_the_new_daemon_to_the_others() {
    let mut app = scene("everything-copying");
    app.dismiss_everything();
    let now = (app.clock)();
    app.everything.kept = Some(kept(OWN, now));
    app = go_on(app, 1_000);
    assert_eq!(app.everything.kept, None);
    assert_eq!(step(&app, &server()), Some(Step::Loading));
    met(&mut app, OWN);
    app.others.get_mut(SERVER).unwrap().renewal = None;
    app = go_on(app, 2_000);
    assert_eq!(app.everything.run, None);
    assert_eq!(told(&app), 1);
}

#[test]
fn a_version_that_did_not_come_is_said_and_an_old_note_is_not() {
    for (version, late, says) in [("99.0.0", 0, 1), ("99.0.0", 11 * 60_000, 0), (OWN, 11 * 60_000, 0)] {
        let mut app = scene("everything");
        app.everything.kept = Some(kept(version, (app.clock)()));
        app = go_on(app, late);
        assert_eq!((told(&app), app.everything.run.is_some()), (says, false), "{version} {late}");
    }
}

#[test]
fn a_computer_that_does_not_answer_is_not_waited_for() {
    let mut app = scene("everything-copying");
    app = go_on(app, 0);
    app.others.get_mut(SERVER).unwrap().renewal = Some(Renewal::Restarting { gone: true });
    app = go_on(app, 9 * 60_000);
    assert_eq!(step(&app, &server()), Some(Step::Restarting));
    app = go_on(app, 10 * 60_000);
    assert_eq!(step(&app, &server()), Some(Step::Failed));
}

#[test]
fn nobody_is_asked_before_the_window_was_there_for_a_while() {
    let mut app = App::new();
    app.connection = Connection::Connected;
    // Nobody is at the other end, so what is asked stays without an answer.
    let folder = tempfile::tempdir().unwrap();
    let link = Link::start(Profile::new(folder.path().to_owned()), |_| Ok(()), |_| {}).unwrap();
    app.link = Some(link);
    // Not at all until the window waits for it.
    app = go_on(app, 60 * 60_000);
    assert!(app.everything.looked.is_empty());
    app.await_programs();
    app = go_on(app, FIRST - 5_000);
    assert!(app.everything.looked.is_empty());
    app = go_on(app, FIRST + 1_000);
    assert!(app.everything.looked.contains_key(&None));
}
