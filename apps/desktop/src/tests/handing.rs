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
fn a_project_that_was_just_brought_is_trusted_in_the_dialog() {
    let mut window = Window::sized((1200.0, 900.0), |app| *app = scene("hand-over-trust"));
    window.settle();
    let app = &window.rt.state;
    let handing = app.handing.as_ref().unwrap();
    assert!(handing.project.is_none(), "another repository would be refused there");
    let own = app.state.threads[&handing.thread].project.unwrap();
    let there = app.alike(own).into_iter().find(|it| !it.trusted).unwrap().id;
    assert!(window.shows(texts().trust_yes));
    // As if it was pressed and the daemon there said so.
    window.rt.update(|app, tx| {
        app.state.projects.get_mut(&there).unwrap().trusted = true;
        app.hear_in(News::Accounts(app.accounts.clone()), tx);
    });
    window.settle();
    assert_eq!(window.rt.state.handing.as_ref().unwrap().project, Some(there));
    assert!(!window.shows(texts().trust_yes));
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

mod fetching {
    use crucible_client::Update;
    use crucible_client::ssh::{Found, Host, Trouble};
    use crucible_proto::machine::{Answers, MachineAct, MachineNow, Moved, VmRuns};
    use crucible_proto::{Failure, Overview, Reason, ThreadId};

    use super::*;
    use crate::handing::fetch::{Goal, Place, Stage};
    use crate::hosts::Asked;
    use crate::others::Reach;

    fn machines(window: &mut Window, change: impl FnOnce(&mut Vec<MachineNow>)) {
        let mut machines = window.rt.state.hosts.known[&None].clone();
        change(&mut machines);
        let said = News::Hosts(None, Asked::Look, Ok(Reply::Machines { machines }));
        window.rt.update(|app, tx| app.hear_in(said, tx));
    }

    fn runs(all: &mut [MachineNow], vm: &str, how: VmRuns) {
        let seen = all[0].seen.as_mut().unwrap();
        seen.vms.iter_mut().find(|it| it.id.as_deref() == Some(vm)).unwrap().runs = how;
    }

    fn stage(window: &Window) -> Option<Stage> {
        window.rt.state.fetching.first().map(|it| it.stage.clone())
    }

    fn begin(place: Place) -> (Window, ThreadId) {
        let mut window = Window::sized((1200.0, 900.0), |app| *app = scene("continue-on-failed"));
        let thread = window.rt.state.open.unwrap();
        window.rt.update(|app, _| app.continue_on(thread, Goal::Fetch(place)));
        (window, thread)
    }

    fn found(daemon: bool) -> Found {
        let daemon = daemon.then(|| env!("CARGO_PKG_VERSION").to_owned());
        Found { system: "none".into(), machine: "none".into(), daemon, ..Found::default() }
    }

    /// Its SSH server lets somebody in, and then the daemon there answers.
    fn answers(window: &mut Window, address: &str) {
        let host = Host::parse(address).unwrap();
        window.rt.update(|app, tx| {
            app.hear_in(News::Looked(host, Ok(found(true))), tx);
            assert_eq!(app.fetching[0].stage, Stage::Joining);
            assert!(app.others.get(address).is_some());
            let overview = Update::Snapshot { seq: 0, overview: Overview::default() };
            app.hear_in(News::Other(address.into(), Box::new(overview)), tx);
            // Without its accounts nothing can be chosen yet.
            assert!(app.handing.is_none());
            app.hear_in(News::OtherAccounts(address.into(), app.accounts.clone()), tx);
        });
    }

    #[test]
    fn a_thread_goes_into_a_new_virtual_machine_once_that_answers() {
        let (mut window, thread) = begin(Place::Template("atlas".into(), "bob".into()));
        assert!(matches!(stage(&window), Some(Stage::Making { .. })));
        window.rt.update(|app, _| app.hosts.pressed(None, "atlas/+", MachineAct::Look));
        // Another one from the same template is no answer, and neither is it before it is done.
        machines(&mut window, |all| {
            let mut new = all[0].machine.vms[0].clone();
            (new.id, new.name) = ("robert".into(), "Robert".into());
            all[0].machine.vms.push(new);
        });
        assert!(matches!(stage(&window), Some(Stage::Making { .. })));
        let known = window.rt.state.hosts.known[&None].clone();
        let made = News::Hosts(None, Asked::Act("atlas/+".into()), Ok(Reply::Machines { machines: known }));
        window.rt.update(|app, tx| app.hear_in(made, tx));
        assert_eq!(window.rt.state.fetching[0].place, Place::Vm("atlas".into(), "robert".into()));
        assert_eq!(stage(&window), Some(Stage::Looking));
        answers(&mut window, "@atlas/robert");
        let app = &window.rt.state;
        assert!(app.fetching.is_empty());
        let handing = app.handing.as_ref().expect("the user chooses what goes along");
        assert_eq!((handing.thread, handing.to.clone()), (thread, Some(Some("@atlas/robert".into()))));
        assert!(handing.account.is_some() && handing.project.is_none());
        assert_eq!(app.name_of(&Some("@atlas/robert".into())), "Robert");
    }

    #[test]
    fn what_sleeps_is_woken_and_what_is_off_is_started() {
        let (mut window, _) = begin(Place::Vm("home-server".into(), "win11".into()));
        assert_eq!(stage(&window), Some(Stage::Waking));
        // It still sleeps when it is looked at in between.
        machines(&mut window, |_| {});
        assert_eq!(stage(&window), Some(Stage::Waking));
        machines(&mut window, |all| {
            let mut seen = all[0].seen.clone().unwrap();
            seen.vms.truncate(1);
            (seen.vms[0].id, seen.vms[0].runs) = (Some("win11".into()), VmRuns::Off);
            assert_eq!(seen.answers, Answers::Yes);
            all[1].seen = Some(seen);
        });
        assert_eq!(stage(&window), Some(Stage::Starting));
        machines(&mut window, |all| {
            all[1].seen.as_mut().unwrap().vms[0].runs = VmRuns::Running;
        });
        assert_eq!(stage(&window), Some(Stage::Looking));
    }

    #[test]
    fn why_it_did_not_get_ready_is_said_at_the_thread_and_can_be_tried_again() {
        let texts = texts();
        let (mut window, _) = begin(Place::Vm("atlas".into(), "bobby".into()));
        assert_eq!(stage(&window), Some(Stage::Starting));
        let full = Err(Failure::from(Reason::MachineFull));
        let refused = News::Hosts(None, Asked::Act("atlas/bobby".into()), full);
        window.rt.update(|app, tx| app.hear_in(refused, tx));
        window.settle();
        assert!(window.rt.state.problem.is_none() && window.shows(texts.because_machine_full));
        machines(&mut window, |all| runs(all, "bobby", VmRuns::Running));
        window.settle();
        assert!(matches!(stage(&window), Some(Stage::Failed(_))), "it only goes on when the user says so");
        window.click("/fetch-again");
        assert_eq!(stage(&window), Some(Stage::Looking));
        let host = Host::parse("@atlas/bobby").unwrap();
        let denied = News::Looked(host.clone(), Err(Trouble::Denied));
        window.rt.update(|app, tx| app.hear_in(denied, tx));
        assert_eq!(stage(&window), Some(Stage::Failed(texts.machine_denied.into())));
        window.rt.update(|app, _| app.fetching[0].stage = Stage::Looking);
        window.rt.update(|app, tx| app.hear_in(News::Looked(host, Ok(found(false))), tx));
        assert_eq!(stage(&window), Some(Stage::Failed(texts.machine_by_hand.into())));
        window.settle();
        window.click("/stop-fetching");
        assert!(window.rt.state.fetching.is_empty());
    }

    #[test]
    fn what_goes_off_again_or_never_answers_is_not_waited_for_without_end() {
        let texts = texts();
        let (mut window, _) = begin(Place::Vm("atlas".into(), "bobby".into()));
        machines(&mut window, |all| {
            runs(all, "bobby", VmRuns::Off);
            all[0].vms_doing.insert("bobby".into(), crucible_proto::machine::Doing::Starting);
        });
        assert_eq!(stage(&window), Some(Stage::Starting));
        machines(&mut window, |all| all[0].vms_doing.clear());
        assert_eq!(stage(&window), Some(Stage::Failed(texts.fetch_went_off.into())));

        machines(&mut window, |all| runs(all, "bobby", VmRuns::Running));
        window.rt.update(|app, _| app.clock = || 1_000_000);
        window.settle();
        window.click("/fetch-again");
        let host = Host::parse("@atlas/bobby").unwrap();
        window.rt.update(|app, tx| app.hear_in(News::Looked(host, Ok(found(true))), tx));
        window.rt.update(|app, _| app.clock = || 1_000_000 + 179_000);
        machines(&mut window, |_| {});
        assert_eq!(stage(&window), Some(Stage::Joining));
        window.rt.update(|app, _| app.clock = || 1_000_000 + 181_000);
        machines(&mut window, |_| {});
        assert_eq!(stage(&window), Some(Stage::Failed(texts.fetch_silent.into())));
    }

    #[test]
    fn nothing_opens_while_the_user_is_at_another_thread() {
        let (mut window, thread) = begin(Place::Vm("atlas".into(), "rob".into()));
        assert_eq!(stage(&window), Some(Stage::Looking));
        window.rt.update(|app, _| app.new_thread(None));
        answers(&mut window, "@atlas/rob");
        assert_eq!(stage(&window), Some(Stage::Ready));
        assert!(window.rt.state.handing.is_none());
        window.rt.update(|app, tx| {
            app.open(thread);
            app.hear_in(News::Accounts(app.accounts.clone()), tx);
        });
        assert!(window.rt.state.handing.is_some() && window.rt.state.fetching.is_empty());
    }

    #[test]
    fn a_place_that_answers_is_listed_once() {
        let mut window = Window::sized((1200.0, 900.0), |app| *app = scene("continue-on-failed"));
        window.rt.update(|app, _| {
            let names = |app: &crate::app::App| -> Vec<_> {
                app.goals(&None).into_iter().map(|it| (it.name, it.first.is_some())).collect()
            };
            let of = |name: &str, first| (name.to_owned(), first);
            let before = names(app);
            assert!(before.contains(&of("Rob", false)) && before.contains(&of("Bobby", true)));
            assert!(!before.iter().any(|it| it.0 == "Robin"), "it is still being made");
            app.join(vec!["@atlas/rob".into()]);
            app.others.get_mut("@atlas/rob").unwrap().reach = Reach::Connected;
            assert_eq!(names(app).iter().filter(|it| it.0 == "Rob").count(), 1);
            assert!(!app.goals(&Some("@atlas/rob".into())).iter().any(|it| it.name == "Rob"));
        });
    }

    #[test]
    fn a_machine_that_was_not_looked_at_yet_is_asked_for_again_soon() {
        let mut window = Window::sized((1200.0, 900.0), |app| *app = scene("harbor"));
        window.rt.update(|app, _| (app.fetching, app.list.menu) = (Vec::new(), None));
        let asks = |window: &mut Window| {
            window.rt.update(|app, tx| {
                let now = (app.clock)();
                app.hosts.asked = Some(now - 5_000);
                app.watch_hosts(now, tx);
            });
            // It was set to now, or stayed five seconds ago.
            let app = &window.rt.state;
            app.hosts.asked.unwrap() + 4_000 > (app.clock)()
        };
        let machines = scene("continue-on-failed").hosts.known.clone();
        window.rt.update(|app, _| {
            app.hosts.known = machines;
            for now in app.hosts.known.values_mut().flatten() {
                now.doing = None;
                now.vms_doing.clear();
                now.seen.get_or_insert_default();
            }
        });
        assert!(!asks(&mut window));
        window.rt.update(|app, _| app.hosts.known.get_mut(&None).unwrap()[0].seen = None);
        assert!(asks(&mut window));
    }

    #[test]
    fn an_agent_asks_to_go_on_and_is_told_what_to_do_there() {
        let mut window = Window::sized((1200.0, 900.0), |app| *app = scene("continue-on-asked"));
        window.settle();
        let thread = window.rt.state.open.unwrap();
        assert!(window.shows("The installer can only be built and tried on Windows."));
        window.click("/go");
        let app = &window.rt.state;
        assert_eq!(app.fetching[0].place, Place::Template("atlas".into(), "bob".into()));
        window.settle();
        assert!(!window.shows(texts().onward_yes), "it says how far it is instead");
        // Any way there tells the agent what it asked for.
        window.rt.update(|app, _| {
            app.stop_fetching(thread);
            app.ask_to_hand_over(thread);
            let handing = app.handing.as_mut().unwrap();
            assert_eq!(handing.first.as_deref(), Some("Build the installer and try it."));
            handing.step = Step::Opening { thread };
            app.handed(Ok(Reply::Done));
            assert!(app.handing.is_none());
            assert_eq!(app.first_there.as_ref().map(|it| it.0), Some(thread));
            app.send_first();
            assert!(app.first_there.is_none());
        });
    }

    #[test]
    fn nobody_is_signed_in_there_so_the_dialog_offers_it() {
        let texts = texts();
        let mut window = Window::sized((1200.0, 900.0), |app| *app = scene("hand-over-sign-in"));
        window.settle();
        let said = texts.hand_over_signed_out.replacen("{}", "Rob", 1);
        assert!(window.shows(&said) && window.shows(texts.sign_in));
        window.rt.update(|app, tx| {
            let mut accounts = app.accounts_at(&Some("@atlas/rob".into())).to_vec();
            accounts.iter_mut().for_each(|it| it.signed_out = false);
            app.hear_in(News::OtherAccounts("@atlas/rob".into(), accounts), tx);
        });
        window.settle();
        assert!(!window.shows(&said) && !window.shows(texts.sign_in));
    }

    #[test]
    fn an_agent_asks_to_go_back_and_its_virtual_machine_is_deleted_after_that() {
        let texts = texts();
        let mut window = Window::sized((1200.0, 900.0), |app| *app = scene("go-back-asked"));
        window.settle();
        let thread = window.rt.state.open.unwrap();
        let here = window.rt.state.here.clone();
        assert!(window.shows(&texts.onward_back_asks.replacen("{}", &here, 1)));
        window.click("/go");
        window.settle();
        let handing = window.rt.state.handing.as_ref().expect("the user chooses what goes along");
        assert_eq!((handing.thread, handing.to.clone()), (thread, Some(None)));
        let (first, left) = (handing.first.as_deref(), handing.left.as_ref().unwrap());
        assert_eq!(first, Some("Write down in the release notes how it is installed."));
        let went = window.rt.state.state.threads.values().find(|it| it.gone.is_some()).unwrap();
        assert_eq!(handing.project, went.project, "it goes back into its project");
        assert!(left.delete && window.shows(&texts.hand_over_delete.replacen("{}", "Rob", 1)));
        window.rt.update(|app, _| {
            app.handing.as_mut().unwrap().left.as_mut().unwrap().head = Some("abc".into());
            let (machine, act) = app.given_back(app.handing.as_ref().unwrap()).unwrap();
            let moved = Some(Moved { folder: r"C:\Users\bob\crucible".into(), head: "abc".into() });
            let delete = MachineAct::Delete { vm: "rob".into(), unsaved: false, moved };
            assert_eq!((machine.as_str(), act), ("atlas", delete));
        });
        window.press_on("the switch", |it| it.path.contains("/left") && it.path.contains("switch"));
        window.settle();
        let app = &window.rt.state;
        assert!(app.given_back(app.handing.as_ref().unwrap()).is_none());
    }

    #[test]
    fn a_virtual_machine_with_other_threads_or_from_long_ago_stays_unless_the_user_says_so() {
        let deletes = |change: fn(&mut crate::app::App, ThreadId)| {
            let mut window = Window::sized((1200.0, 900.0), |app| *app = scene("go-back-asked"));
            let thread = window.rt.state.open.unwrap();
            window.rt.update(|app, _| {
                change(app, thread);
                app.hand_over_to(thread, None);
            });
            window.rt.state.handing.as_ref().unwrap().left.as_ref().map(|it| it.delete)
        };
        assert_eq!(deletes(|_, _| {}), Some(true));
        let old = |app: &mut crate::app::App, thread| {
            app.state.threads.get_mut(&thread).unwrap().created += 3 * 60 * 60 * 1000;
        };
        assert_eq!(deletes(old), Some(false));
        let more = |app: &mut crate::app::App, thread| {
            let other = crucible_proto::Thread { id: ThreadId::new(), ..app.state.threads[&thread].clone() };
            app.others.homes.put(crate::others::Thing::Thread(other.id), &"@atlas/rob".into());
            app.state.threads.insert(other.id, other);
        };
        assert_eq!(deletes(more), Some(false));
        // One that nobody made from a template is never offered.
        let own = |app: &mut crate::app::App, _| {
            app.hosts.known.get_mut(&None).unwrap()[0].machine.vms[0].copy = None;
        };
        assert_eq!(deletes(own), None);
    }
}
