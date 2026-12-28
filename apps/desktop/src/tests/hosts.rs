//! The machines a daemon looks after: how one is described, tried, switched and forgotten.

use crucible_proto::machine::{Doing, MachineAct, MachineSeen, VmPower};
use crucible_proto::{Failure, Reason, Reply};
use rune::TextEdit;

use super::{Window, scene, texts};
use crate::hosts::{Asked, At, Field, State, Tested, VmField};
use crate::link::News;
use crate::screen::{Screen, Shown};

fn page(name: &'static str) -> Window {
    let mut window = Window::sized((1340.0, 2200.0), move |app| *app = scene(name));
    window.settle();
    window
}

fn has(window: &Window, part: &str) -> bool {
    window.rt.elements().iter().any(|it| it.path.contains(part))
}

#[test]
fn a_machine_shows_only_what_can_be_done_with_it_now() {
    let texts = texts();
    let window = page("hosts");
    // What sleeps can be woken, and nothing is said of its virtual machines.
    assert!(has(&window, "host-home-server/head/wake") && !has(&window, "host-home-server/head/shut-down"));
    assert!(!has(&window, "host-home-server/vms/vm-win11/head/power"));
    // What runs can be shut down and shown, and so can its virtual machines, unless they are off.
    assert!(has(&window, "host-atlas/head/shut-down") && has(&window, "host-atlas/head/screen"));
    assert!(has(&window, "vm-win11/head/screen") && !has(&window, "vm-builder/head/screen"));
    assert!(window.shows(texts.host_asleep) && window.shows(texts.host_online));
}

#[test]
fn a_running_machine_is_only_shut_down_after_a_yes_that_names_its_virtual_machines() {
    let mut window = page("hosts");
    window.press_on("shut down", |it| it.path.ends_with("host-atlas/head/shut-down"));
    window.settle();
    assert_eq!(window.rt.state.hosts.asking, Some((None, "atlas".into(), MachineAct::ShutDown)));
    assert!(window.shows(&texts().host_ends_vms.replacen("{}", "Windows 11", 1)));
    window.press_on("cancel", |it| it.path.contains("ask-host") && it.path.ends_with("/cancel"));
    window.settle();
    assert_eq!(window.rt.state.hosts.asking, None);
}

#[test]
fn a_new_machine_needs_an_address_and_says_what_is_wrong_with_it() {
    let texts = texts();
    let mut window = page("hosts-new");
    let type_in = |window: &mut Window, at: At, said: &str| {
        let said = TextEdit::new(said);
        window.rt.update(|app, _| {
            *app.hosts.editing.as_mut().and_then(|it| it.field(at)).expect("the field") = said;
        });
        window.settle();
    };
    // Nothing is wrong before anything is written.
    assert!(window.shows(texts.host_test_why));
    type_in(&mut window, At::Own(Field::Target), "anna@atlas");
    type_in(&mut window, At::Own(Field::Mac), "nonsense");
    assert!(window.shows(texts.wrong_mac));
    type_in(&mut window, At::Own(Field::Mac), "");
    assert!(window.shows(texts.host_test_why));
}

#[test]
fn what_was_found_is_offered_and_added_with_a_press() {
    let texts = texts();
    let mut window = page("hosts-tested");
    assert!(window.shows(texts.vms_found));
    window.press_on("the found one", |it| it.path.ends_with("found-builder"));
    window.settle();
    let draft = window.rt.state.hosts.editing.as_ref().unwrap();
    assert_eq!(draft.shows(At::Vm(1, VmField::Domain)).text, "builder");
    // The other results stay on show for the next one.
    assert!(draft.result().is_some() && !window.shows(texts.vms_found));
    window.press_on("remove", |it| it.path.ends_with("vm-1/names/end/remove"));
    window.settle();
    assert_eq!(window.rt.state.hosts.editing.as_ref().unwrap().vms.len(), 1);
}

#[test]
fn an_answer_that_comes_too_late_is_not_shown() {
    let mut window = page("hosts-new");
    let seen = || News::Hosts(None, Asked::Test, Ok(Reply::MachineSeen(Box::<MachineSeen>::default())));
    window.rt.update(|app, _| app.hear(seen()));
    assert!(window.rt.state.hosts.editing.as_ref().unwrap().result().is_none());
    window.rt.update(|app, _| {
        app.hosts.editing.as_mut().unwrap().found(Some(Tested::Running));
        app.hear(seen());
    });
    let tested = window.rt.state.hosts.editing.as_ref().unwrap().result();
    assert!(matches!(tested, Some(Tested::Seen(_))));
}

#[test]
fn a_machine_that_was_not_saved_stays_in_its_dialog_with_the_reason() {
    let mut window = page("hosts-filled");
    window.rt.update(|app, _| {
        let draft = app.hosts.editing.as_mut().unwrap();
        draft.found(None);
        draft.saving = true;
        app.hear(News::Hosts(None, Asked::Save, Err(Failure::from(Reason::BadMachine))));
    });
    window.settle();
    assert!(window.shows(texts().because_bad_machine));
    assert!(!window.rt.state.hosts.editing.as_ref().unwrap().saving);
    // Once it is saved, the dialog goes and the machine is listed.
    let machines = scene("hosts").hosts.known.remove(&None).unwrap();
    window.rt.update(|app, _| app.hear(News::Hosts(None, Asked::Save, Ok(Reply::Machines { machines }))));
    window.settle();
    assert!(window.rt.state.hosts.editing.is_none() && window.shows("Atlas"));
}

#[test]
fn a_new_copy_is_asked_for_with_its_size() {
    let texts = texts();
    let mut window = page("hosts-copies");
    assert!(window.shows(texts.copy_making) && has(&window, "vm-rob/head/power"));
    window.press_on("new", |it| it.path.ends_with("template-bob/head/copy"));
    window.settle();
    assert!(window.shows(&texts.copy_new.replacen("{}", "Bob", 1)));
    let making = |window: &mut Window, name: &str, memory: &str| {
        let (name, memory) = (TextEdit::new(name), TextEdit::new(memory));
        window.rt.update(|app, _| {
            let making = app.hosts.making.as_mut().expect("the dialog");
            (making.name, making.memory) = (name, memory);
        });
        window.settle();
    };
    let act = |window: &Window| {
        window
            .rt
            .elements()
            .iter()
            .any(|it| it.path.contains("make-copy") && it.path.ends_with("/act") && !it.disabled)
    };
    assert!(act(&window));
    making(&mut window, "not a name", "8");
    assert!(!act(&window));
    making(&mut window, "", "0.5");
    assert!(!act(&window));
    making(&mut window, "robert", "1.5");
    window.press_on("create", |it| it.path.contains("make-copy") && it.path.ends_with("/act"));
    window.settle();
    assert!(window.rt.state.hosts.making.is_none());
}

#[test]
fn a_copy_with_work_in_it_is_asked_about_again() {
    let texts = texts();
    let mut window = page("hosts-copies");
    let failure = |reason: Reason, more: &str| {
        let failure = Failure::from(reason);
        let message = format!("{}:{more}", failure.message);
        News::Hosts(None, Asked::Act("atlas/rob".into()), Err(Failure { message, ..failure }))
    };
    window.rt.update(|app, _| app.hear(failure(Reason::WorkLeft, "\nC:\\work")));
    window.settle();
    let delete = MachineAct::Delete { vm: "rob".into(), unsaved: true, moved: None };
    assert_eq!(window.rt.state.hosts.asking, Some((None, "atlas".into(), delete)));
    assert!(window.shows(texts.copy_delete_left) && window.shows("C:\\work"));
    window.press_on("cancel", |it| it.path.contains("ask-host") && it.path.ends_with("/cancel"));
    window.rt.update(|app, _| app.hear(failure(Reason::WorkUnseen, "")));
    window.settle();
    assert!(window.shows(texts.copy_delete_unseen) && !window.shows("C:\\work"));
    // Everything else is a problem like any other.
    window.rt.update(|app, _| {
        app.hosts.asking = None;
        app.hear(failure(Reason::MachineFull, ""));
    });
    assert!(window.rt.state.hosts.asking.is_none() && window.rt.state.problem.is_some());
}

#[test]
fn others_only_give_up_memory_once_the_user_says_so() {
    let texts = texts();
    let mut window = page("hosts-share");
    let size = |mb: u64| crate::storage::memory(mb << 20, texts);
    let share = MachineAct::Vm { vm: "bobby".into(), act: VmPower::StartSharing };
    assert_eq!(window.rt.state.hosts.asking, Some((None, "atlas".into(), share)));
    let gives = texts.memory_gives.replacen("{}", "Rob", 1).replacen("{}", &size(16384), 1).replacen(
        "{}",
        &size(8448),
        1,
    );
    assert!(window.shows(texts.memory_ask) && window.shows(&gives));
    window.press_on("start", |it| it.path.contains("ask-host") && it.path.ends_with("/act"));
    window.settle();
    assert!(window.rt.state.hosts.asking.is_none());
    // If that is not enough either, it says who has the memory.
    let failure = Failure::from(Reason::MachineFull);
    let message = format!("{}\nrob|16384|9216", failure.message);
    let said = Err(Failure { message, ..failure });
    window.rt.update(|app, _| app.hear(News::Hosts(None, Asked::Act("atlas/bobby".into()), said)));
    let problem = window.rt.state.problem.as_ref().map(|it| crate::reason::said(it, texts)).unwrap();
    assert!(problem.starts_with(texts.because_machine_full) && problem.contains("Rob"), "{problem}");
    assert!(problem.contains(&size(16384)) && problem.contains(&size(9216)), "{problem}");
}

#[test]
fn an_older_daemon_simply_has_no_machines() {
    let mut window = page("hosts-none");
    window.rt.update(|app, _| {
        app.hosts.known.clear();
        app.hear(News::Hosts(None, Asked::Look, Err(Failure::from(Reason::Unknown))));
    });
    window.settle();
    assert!(window.shows(texts().hosts_none) && window.rt.state.problem.is_none());
}

#[test]
fn what_is_under_way_goes_before_what_was_seen() {
    let known = scene("hosts").hosts.known.remove(&None).unwrap();
    let states: Vec<_> = known.iter().map(|it| State::of(&it.machine, it.seen.as_ref(), it.doing)).collect();
    assert_eq!(states, [State::Asleep, State::Online]);
    let now = State::of(&known[1].machine, known[1].seen.as_ref(), Some(Doing::Restarting));
    assert_eq!(now, State::Doing(Doing::Restarting));
    let mut unwakeable = known[0].machine.clone();
    unwakeable.wake = None;
    assert_eq!(State::of(&unwakeable, known[0].seen.as_ref(), None), State::Offline);
}

#[test]
fn forcing_a_virtual_machine_off_says_what_is_lost() {
    let mut window = page("hosts");
    let act = MachineAct::Vm { vm: "win11".into(), act: VmPower::PowerOff };
    window.rt.update(|app, _| app.hosts.asking = Some((None, "atlas".into(), act)));
    window.settle();
    let texts = texts();
    assert!(window.shows(&texts.host_force_off_ask.replacen("{}", "Windows 11", 1)));
    assert!(window.shows(texts.host_force_off_why));
}

#[test]
fn the_screen_gets_the_keys_once_the_user_takes_control() {
    let mut window = page("vm-screen");
    let focused = |window: &Window| {
        window.rt.elements().iter().find(|it| it.focused).map(|it| it.path.clone()).unwrap_or_default()
    };
    assert!(!has(&window, "ctrl-alt-del") && !focused(&window).ends_with("/machine-picture"));
    window.press_on("take control", |it| it.path.ends_with("bar/control"));
    window.settle();
    assert!(window.rt.state.screen.as_ref().unwrap().control && has(&window, "ctrl-alt-del"));
    assert!(focused(&window).ends_with("/machine-picture"), "{}", focused(&window));
}

#[test]
fn a_desktop_over_rdp_takes_the_keys_from_the_start() {
    let window = page("hosts-desktop");
    let picture = window.rt.elements().iter().find(|it| it.focused).unwrap().path.clone();
    assert!(picture.ends_with("/machine-picture"), "{picture}");
    assert!(has(&window, "bar/ctrl-alt-del") && !has(&window, "bar/control"));
}

#[test]
fn a_plain_screen_says_why_it_is_not_the_better_one() {
    let mut window = page("hosts-without-rdp");
    let texts = texts();
    let says = |why: &str| texts.rdp_failed.replacen("{}", why, 1);
    assert!(window.shows(&says(texts.rdp_refused)) && has(&window, "bar/control"));
    let shown = window.rt.state.screen.as_ref().unwrap().shown.clone();
    window.rt.update(|app, _| {
        let screen = crate::screen::Screen::still(None, shown, rune::Pixels::from_rgba(1, 1, vec![9; 4]));
        app.screen = Some(screen.without_rdp(""));
    });
    window.settle();
    assert!(window.shows(&says(texts.rdp_unanswered)));
}

#[test]
fn a_windows_that_cannot_say_what_it_is_still_shows_its_desktop() {
    use crucible_proto::machine::{Answers, SignIn};
    let mut window = page("hosts-asleep");
    let screens =
        |window: &Window| window.rt.elements().iter().filter(|it| it.path.ends_with("/screen")).count();
    let before = screens(&window);
    let answers = |window: &mut Window, answers| {
        window.rt.update(|app, _| {
            let now = &mut app.hosts.known.get_mut(&None).unwrap()[0];
            now.machine.rdp = Some(SignIn::default());
            now.seen.as_mut().unwrap().answers = answers;
        });
        window.settle();
    };
    answers(&mut window, Answers::No);
    assert_eq!(screens(&window), before);
    answers(&mut window, Answers::Badly);
    assert_eq!(screens(&window), before + 1);
}

#[test]
fn agents_may_do_with_a_machine_only_what_is_switched_on() {
    let texts = texts();
    let mut window = page("hosts-tested");
    let may = |window: &Window| window.rt.state.hosts.editing.as_ref().unwrap().agents;
    assert!(!may(&window).any());
    window.press_on("power", |it| it.path.contains("/agents/power/switch") && it.focusable);
    window.settle();
    assert!(may(&window).power && !may(&window).see && !may(&window).run && !may(&window).control);
    let machine = window.rt.state.hosts.editing.as_ref().unwrap().machine(&[]).unwrap();
    assert!(machine.agents.power);
    // The list says it in a few words.
    let mut window = page("hosts");
    assert!(window.shows(texts.host_agents_none));
    window.rt.update(|app, _| {
        app.hosts.known.get_mut(&None).unwrap()[0].machine.agents = machine.agents;
    });
    window.settle();
    assert!(window.shows(&texts.host_agents_may.replacen("{}", texts.host_powers, 1)));
}

#[test]
fn a_screen_says_that_an_agent_uses_it() {
    let mut window = page("hosts");
    window.rt.update(|app, _| {
        let shown = Shown::Host { machine: "atlas".into(), vm: None, name: "Atlas".into() };
        app.screen = Some(Screen::still(None, shown, rune::Pixels::new()));
    });
    window.settle();
    assert!(!window.shows(texts().screen_used_by_agent));
    window.rt.update(|app, _| {
        app.hosts.known.get_mut(&None).unwrap()[1].agent_uses = vec![None];
    });
    window.settle();
    assert!(window.shows(texts().screen_used_by_agent));
}

#[test]
fn the_sidebar_leads_to_the_machines_once_there_are_any() {
    let texts = texts();
    let mut window = page("hosts-changing");
    // Whatever starts or stops is said without opening anything.
    assert!(has(&window, "hosts-changing") && window.shows(texts.host_starting));
    window.press_on("machines", |it| it.path.ends_with("/hosts-aside-trigger/hosts"));
    window.settle();
    assert!(window.rt.state.hosts.shown && has(&window, "host-atlas/head/shut-down"));
    // What ends something asks there as well.
    window.press_on("shut down", |it| it.path.ends_with("host-atlas/head/shut-down"));
    window.settle();
    assert_eq!(window.rt.state.hosts.asking, Some((None, "atlas".into(), MachineAct::ShutDown)));
    window.press_on("cancel", |it| it.path.contains("ask-host") && it.path.ends_with("/cancel"));
    window.settle();
    window.press_on("settings", |it| it.path.ends_with("head/settings"));
    window.settle();
    assert!(!window.rt.state.hosts.shown && window.rt.state.page == Some(crate::settings::Page::Machines));
    window.rt.update(|app, _| {
        app.page = None;
        app.hosts.known.clear();
    });
    window.settle();
    assert!(!has(&window, "hosts-aside-trigger") && !has(&window, "hosts-changing"));
}

#[test]
fn a_new_thread_can_have_its_work_done_on_a_machine() {
    let texts = texts();
    let mut window = page("work-on");
    window.press_on("work on", |it| it.path.ends_with("/work-on"));
    window.settle();
    // Only where agents may run commands, and only in a guest that lets the daemon in.
    assert!(window.shows(texts.work_on_not_allowed) && window.shows(texts.work_on_no_guest));
    window.press_on("Atlas", |it| it.path.ends_with("/work-on-atlas"));
    window.settle();
    let on = |vm: Option<&str>| {
        Some(crucible_proto::WorkOn { machine: "atlas".into(), vm: vm.map(str::to_owned) })
    };
    assert_eq!((window.rt.state.work_on.clone(), window.rt.state.choosing_place), (on(None), None));
    // What is gone stays to be seen, so that nobody wonders why the agent stops.
    window.rt.update(|app, _| app.work_on = on(Some("gone")));
    window.settle();
    assert!(window.shows(texts.work_on_gone));
    // Without machines there is nothing to choose.
    window.rt.update(|app, _| {
        app.work_on = None;
        app.hosts.known.clear();
    });
    window.settle();
    assert!(!has(&window, "/work-on"));
}

#[test]
fn an_open_thread_says_in_its_details_where_it_works() {
    let mut window = page("work-on-thread");
    assert!(window.shows("Atlas › Builder"));
    window.press_on("work on", |it| it.path.ends_with("/details-work-on"));
    window.settle();
    assert!(window.rt.state.choosing_place.is_some());
}

#[test]
fn rules_can_be_seen_for_one_computer_alone() {
    let texts = texts();
    let mut window = page("rules");
    // Two computers differ in this one.
    assert!(window.shows(texts.applies_across));
    assert!(window.rt.state.is_mixed(|it| it.resume) && !window.rt.state.is_mixed(|it| it.awake));
    window.press_on("environments", |it| it.path.ends_with("/scope-environments"));
    window.settle();
    window.press_on("server", |it| it.path.ends_with("/scope-on-anna@server"));
    window.settle();
    assert_eq!(window.rt.state.scope_home(), Some(Some("anna@server".into())));
    assert!(window.rt.state.terms().resume && !window.rt.state.state.terms.resume);
    // A project has no such rules, and one that is gone leaves those of all.
    window.rt.update(|app, _| app.show_scope(app.state.projects.keys().next().copied()));
    window.settle();
    assert!(window.rt.state.scope_home().is_none());
    window.press_on("environments", |it| it.path.ends_with("/scope-environments"));
    window.settle();
    assert!(!has(&window, "/scope-on-anna@server"));
}

#[test]
fn a_template_says_how_up_to_date_it_is_and_is_updated_on_request() {
    let texts = texts();
    let window = page("hosts-updating");
    // One update runs, so nobody starts it again.
    assert!(window.shows(texts.renew_system) && !has(&window, "host-atlas/templates/template-bob/age"));
    assert!(window.shows(texts.template_wakes) && window.shows("rustc.exe: it does not start"));
    assert!(
        !has(&window, "host-home-server/templates/template-bob/head/copy"),
        "nothing is made while it is off"
    );
    let can = |machine: &str| {
        let button = format!("host-{machine}/templates/template-bob/head/update");
        window.rt.elements().iter().any(|it| it.path.ends_with(&button) && !it.disabled)
    };
    assert!(can("home-server") && !can("atlas"));
}

#[test]
fn a_virtual_machine_becomes_an_environment_and_leaves_with_its_machine() {
    use crate::environments::balance::Liking;
    let mut window = page("hosts");
    let address = "@atlas/win11";
    window.rt.update(|app, tx| {
        app.join_within("atlas", Some("win11"), tx);
        assert_eq!(app.others.joining.as_ref().map(|it| it.address()).as_deref(), Some(address));
        app.join_now();
        let home = Some(address.into());
        assert!(app.others.get(address).is_some());
        assert_eq!(app.name_of(&home), "Windows 11");
        assert_eq!(app.share_of(&home), Liking::Never, "no thread goes there by itself");
        // The same again leads to it instead of adding it twice.
        app.join_within("atlas", Some("win11"), tx);
        assert!(app.others.joining.is_none());
        let mut machines = app.hosts.known[&None].clone();
        app.hosts_said(None, Asked::Look, Ok(Reply::Machines { machines: machines.clone() }));
        assert!(app.others.get(address).is_some());
        // What another computer looks after says nothing about those here.
        app.hosts_said(Some("server".into()), Asked::Look, Ok(Reply::Machines { machines: Vec::new() }));
        assert!(app.others.get(address).is_some());
        for it in &mut machines {
            it.machine.vms.retain(|it| it.id != "win11");
        }
        app.hosts_said(None, Asked::Look, Ok(Reply::Machines { machines }));
        assert!(app.others.get(address).is_none());
        assert_eq!(app.share_of(&home), Liking::default(), "another one with its name begins anew");
    });
}
