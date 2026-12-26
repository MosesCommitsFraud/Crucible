//! The computers that threads work on: how one is added, chosen, called and switched off.

use std::sync::Arc;

use crucible_client::Update;
use crucible_client::ssh::{Found, Host, Keys, Trouble};
use crucible_proto::{
    Call, Event, Load, ProjectId, Reason, Repository, Shape, ThreadId, Time, Turn, TurnId, TurnState,
};
use rune::{Key, TextEdit};

use super::{Window, scene, texts};
use crate::app::App;
use crate::daemon::OWN;
use crate::environments::Node;
use crate::environments::balance::Liking;
use crate::environments::renew::Renewal;
use crate::link::News;
use crate::others::{Reach, Thing};

fn has(window: &Window, end: &str) -> bool {
    window.rt.elements().iter().any(|it| it.path.ends_with(end))
}

fn reach(window: &Window, address: &str) -> Reach {
    window.rt.state.others.get(address).expect("a known one").reach.clone()
}

/// The page with one of the computers chosen on the map.
fn chosen(address: &str) -> Window {
    let address: Arc<str> = address.into();
    let mut window = Window::sized((1000.0, 1200.0), move |app| {
        *app = scene("environments");
        app.environments.picked = Some(Node::Computer(Some(address.clone())));
    });
    window.settle();
    window
}

/// Opens what can be done with a computer.
fn menu(window: &mut Window) {
    window.press_on("the menu", |it| it.path.contains("/ends/more/") && it.path.ends_with("-trigger"));
    window.settle();
}

/// A turn that is on its way.
fn running(thread: ThreadId, started: Time) -> Turn {
    Turn {
        at: None,
        id: TurnId::new(),
        thread,
        state: TurnState::Running,
        started,
        ended: None,
        usage: None,
        error: None,
        on_its_own: false,
        shared: false,
        compacts: false,
        fresh: false,
        using: None,
    }
}

#[test]
fn another_computer_is_added_step_by_step() {
    let texts = texts();
    let mut window = Window::new(|app| *app = scene("machine-address"));
    let host = Host::parse("anna@server").unwrap();
    window.settle();
    assert!(window.shows(texts.machine_address_wrong));
    let found = |daemon: Option<&str>| Found { daemon: daemon.map(Into::into), ..Found::default() };
    let hear = |window: &mut Window, news: News| {
        window.rt.update(|app, _| app.hear(news));
        window.settle();
    };
    // A key that changed is never passed over, and one that is not known is only confirmed by the user.
    hear(&mut window, News::Looked(host.clone(), Err(Trouble::Changed)));
    assert!(window.shows(texts.machine_key_changed) && !window.shows(texts.machine_trust));
    let keys = Keys { lines: String::new(), prints: vec!["SHA256:abc (ED25519)".into()] };
    hear(&mut window, News::Keys(host.clone(), Ok(keys)));
    assert!(window.shows("SHA256:abc (ED25519)") && window.shows(texts.machine_trust));
    hear(&mut window, News::Looked(host.clone(), Ok(found(None))));
    assert!(window.shows(texts.machine_by_hand) && window.rt.state.others.all.is_empty());
    // What is said about another address is too late.
    hear(&mut window, News::Looked(Host::parse("other").unwrap(), Ok(found(Some("1.0.0")))));
    assert!(window.rt.state.others.all.is_empty());
    hear(&mut window, News::Looked(host, Ok(found(Some("1.0.0")))));
    assert!(window.rt.state.others.joining.is_none());
    assert_eq!(&*window.rt.state.others.all[0].address, "anna@server");
}

#[test]
fn a_computer_is_shut_down_only_after_asking_and_says_which_agents_stop() {
    let texts = texts();
    // Only one that answers can be shut down.
    let mut window = chosen("laptop");
    menu(&mut window);
    assert!(!has(&window, "/shut-down") && !has(&window, "/restart"));
    let mut window = chosen("anna@server");
    menu(&mut window);
    window.click("/shut-down");
    window.settle();
    assert!(window.shows(&format!("{}: server", texts.shut_down_machine)));
    assert!(!window.shows(&(texts.turns_broken_off)(1)));
    window.click("/buttons/cancel");
    window.settle();
    assert!(!window.shows(&format!("{}: server", texts.shut_down_machine)));
    // An agent starts to work there. A restart now stops it, and the dialog says so.
    let app = &window.rt.state;
    let mut threads = app.state.threads.keys();
    let thread = *threads.find(|it| app.machine_of(Thing::Thread(**it)) == Some("anna@server")).unwrap();
    assert_eq!(app.working_on("anna@server"), 0);
    let event = Box::new(Update::Event { seq: 2, event: Event::Turn(running(thread, app.now)) });
    window.rt.update(|app, _| app.hear(News::Other("anna@server".into(), event)));
    assert_eq!(window.rt.state.working_on("anna@server"), 1);
    window.settle();
    menu(&mut window);
    window.click("/restart");
    window.settle();
    assert!(window.shows(&format!("{}: server", texts.restart_machine)));
    assert!(window.shows(&(texts.turns_broken_off)(1)));
}

#[test]
fn a_computer_that_sleeps_is_woken_by_hand_or_by_what_is_sent_to_it() {
    // Only the one that sleeps can be woken.
    let mut window = chosen("anna@server");
    menu(&mut window);
    assert!(!has(&window, "/wake"));
    let mut window = chosen("laptop");
    assert!(matches!(reach(&window, "laptop"), Reach::Lost(_)));
    menu(&mut window);
    window.click("/wake");
    assert_eq!(reach(&window, "laptop"), Reach::Connecting);
    window.settle();
    menu(&mut window);
    assert!(!has(&window, "/wake"));
    // It falls asleep again before it was reached. Sending to it wakes it too.
    let gone = Box::new(Update::Disconnected { reason: "gone".into() });
    window.rt.update(|app, _| app.hear(News::Other("laptop".into(), gone)));
    assert!(matches!(reach(&window, "laptop"), Reach::Lost(_)));
    window.rt.update(|app, _| {
        let threads = app.state.threads.values();
        let thread =
            threads.filter(|it| app.state.active_turn(it.id).is_none()).map(|it| it.id).next().unwrap();
        app.others.homes.put(Thing::Thread(thread), &"laptop".into());
        app.open(thread);
        app.rewrite("Go on".to_owned());
        app.send();
    });
    assert_eq!(reach(&window, "laptop"), Reach::Connecting);
}

#[test]
fn each_computer_says_how_busy_it_is_and_keeps_saying_what_it_is_while_away() {
    let mut window = chosen("anna@server");
    let texts = texts();
    let says = |window: &Window, said: &str| {
        window.rt.elements().iter().any(|it| it.text.as_deref().is_some_and(|it| it.contains(said)))
    };
    let busy = texts.load_cpu.replacen("{}", "64", 1);
    assert!(says(&window, &busy) && says(&window, "Linux (Debian 13)"));
    // The server goes away. What it said last stays, with the address that wakes it.
    let server: Arc<str> = "anna@server".into();
    let gone = Box::new(Update::Disconnected { reason: "gone".into() });
    window.rt.update(|app, _| app.hear(News::Other(server.clone(), gone)));
    window.rt.update(|app, _| app.hear(News::OtherLoad(server.clone(), Err(Reason::Unknown.into()))));
    window.settle();
    assert!(window.shows("Linux (Debian 13)") && !says(&window, &busy));
    assert!(window.shows(&texts.woken_by.replacen("{}", "a8:a1:59:12:34:56", 1)));
    window.rt.update(|app, _| app.environments.picked = Some(Node::Computer(None)));
    window.settle();
    assert!(says(&window, &texts.load_cpu.replacen("{}", "12", 1)) && says(&window, "Windows 11 Pro"));
}

#[test]
fn a_computer_is_found_and_chosen_on_the_map() {
    let mut window = Window::sized((1000.0, 1200.0), |app| *app = scene("environments"));
    window.settle();
    assert!(has(&window, "/node-this") && has(&window, "/node-laptop"));
    window.rt.update(|app, _| app.environments.sought = TextEdit::new("no such"));
    window.settle();
    assert!(window.shows(texts().map_no_match));
    window.rt.update(|app, _| app.environments.sought = TextEdit::new("LAP"));
    window.settle();
    assert!(window.shows(&(texts().matches)(1)));
    window.click("/bar/find");
    window.press(Key::Enter);
    window.settle();
    assert_eq!(window.rt.state.environments.picked, Some(Node::Computer(Some("laptop".into()))));
    assert!(has(&window, "/details/body/environment-laptop"));
    // Pressed once more it is no longer chosen.
    window.click("/node-laptop");
    assert_eq!(window.rt.state.environments.picked, None);
    // The map is enlarged, and fitted again.
    window.click("/zoom/in");
    window.settle();
    let wide = window.rect("the card", |it| it.path.ends_with("/node-laptop"))[2];
    window.click("/zoom/fit");
    window.settle();
    assert!(window.rect("the card", |it| it.path.ends_with("/node-laptop"))[2] < wide);
}

#[test]
fn a_computer_gets_a_name_and_a_picture_that_the_window_keeps() {
    let mut window = chosen("anna@server");
    menu(&mut window);
    window.click("/rename");
    window.settle();
    window.command('a');
    window.press(Key::Text("Workshop".into()));
    window.press(Key::Enter);
    window.settle();
    let server = Some(Arc::from("anna@server"));
    let app = &mut window.rt.state;
    assert_eq!(app.name_of(&server), "Workshop");
    assert!(app.environments.renaming.is_none());
    assert_eq!(app.shape_of(&server), Shape::Server);
    app.choose_shape(&server, Shape::Laptop);
    assert_eq!(app.shape_of(&server), Shape::Laptop);
    let kept = serde_json::to_string(&app.environments.kept).unwrap();
    assert_eq!(serde_json::from_str::<crate::environments::Kept>(&kept).unwrap(), app.environments.kept);
    // Back to what it is by itself, nothing has to be kept.
    app.choose_shape(&server, Shape::Server);
    app.environments.renaming = Some((server.clone(), TextEdit::new(" ")));
    app.environment_renamed();
    assert_eq!(app.name_of(&server), "server");
    assert!(app.environments.kept.own.is_empty());
}

#[test]
fn what_is_switched_off_leaves_the_window_and_is_not_woken_by_late_words() {
    let mut window = chosen("anna@server");
    let there = |window: &Window| {
        let app = &window.rt.state;
        app.state.threads.keys().any(|it| app.machine_of(Thing::Thread(*it)) == Some("anna@server"))
    };
    assert!(there(&window));
    window.click("/details/body/environment-anna@server/ends/switch");
    window.settle();
    assert_eq!(reach(&window, "anna@server"), Reach::Off);
    assert!(!there(&window) && window.rt.state.is_off("anna@server"));
    window.rt.update(|app, _| app.hear(News::Other("anna@server".into(), Box::new(Update::Resumed))));
    assert_eq!(reach(&window, "anna@server"), Reach::Off);
    window.settle();
    window.click("/details/body/environment-anna@server/ends/switch");
    assert_eq!(reach(&window, "anna@server"), Reach::Connecting);
    assert!(!window.rt.state.is_off("anna@server"));
}

/// A project here, and the same one on the other computer that answers.
fn shared() -> (App, ProjectId, ProjectId) {
    let mut app = scene("environments");
    app.environments.kept.balanced = true;
    let there = app.state.projects.values().find(|it| it.root == "/srv/code/api").unwrap().id;
    let all: Vec<_> = app.state.projects.keys().copied().collect();
    let here = *all.iter().find(|it| app.home_of(Thing::Project(**it)).is_none()).unwrap();
    for id in all {
        app.repositories.insert(id, None);
    }
    for (id, home) in [(here, "github.com/anna/api"), (there, "GitHub.com/Anna/api")] {
        let repository = Repository {
            branch: Some("main".into()),
            branches: vec!["main".into()],
            servers: Vec::new(),
            usual: None,
            home: Some(home.into()),
            within: None,
            address: None,
        };
        app.repositories.insert(id, Some(repository));
    }
    (app, here, there)
}

#[test]
fn a_new_thread_starts_where_there_is_the_most_room_unless_the_user_decided() {
    let load = |cpu| Load { cpus: 8, cpu, memory_used: 20, memory_total: 100, ..Load::default() };
    // Where a new thread in the project here ends up, after both computers said how busy they are.
    let started = |prepare: fn(&mut App), meanwhile: fn(&mut App)| {
        let (mut app, here, there) = shared();
        prepare(&mut app);
        app.new_thread(Some(here));
        app.hear(News::OtherLoad("anna@server".into(), Ok(load(10))));
        assert_eq!(app.project(), Some(here), "not before all have answered");
        meanwhile(&mut app);
        app.hear(News::Load(Ok(load(80))));
        assert!(app.project() == Some(here) || app.project() == Some(there));
        app.project() == Some(there)
    };
    assert!(started(|_| (), |_| ()));
    assert!(!started(|app| app.environments.kept.balanced = false, |_| ()));
    assert!(!started(|app| app.choose_share(&Some("anna@server".into()), Liking::Never), |_| ()));
    assert!(!started(|app| app.others.all[0].accounts.clear(), |_| ()));
    // What was chosen meanwhile belongs to the project it was chosen in.
    assert!(!started(|_| (), |app| app.wished = true));
}

#[test]
fn how_gladly_a_computer_is_taken_is_said_beside_the_folded_settings() {
    let texts = texts();
    let mut window = Window::sized((1000.0, 1200.0), |app| *app = scene("environments-balance"));
    window.settle();
    let said = [(texts.prefers, "server"), (texts.takes_never, "laptop")];
    let said = said.map(|(words, name)| words.replacen("{}", name, 1)).join(" · ");
    assert!(window.shows(&said) && window.shows(texts.balance_detail));
    window.click("/balance/rows/head/open");
    window.settle();
    assert!(!window.shows(texts.balance_detail));
    window.click("/balance/rows/head/switch");
    window.settle();
    assert!(window.shows(texts.balance_off) && !window.rt.state.environments.kept.balanced);
}

#[test]
fn a_computer_with_an_older_daemon_gets_the_one_of_this_window() {
    let texts = texts();
    let mut window = Window::sized((1000.0, 1200.0), |app| {
        *app = scene("environments-old");
        app.language = rune::system_languages().first().cloned();
    });
    window.settle();
    let renewal = |window: &Window| window.rt.state.others.get("anna@server").unwrap().renewal.clone();
    let hear = |window: &mut Window, news: News| {
        window.rt.update(|app, _| app.hear(news));
        window.settle();
    };
    let update = |it: Update| News::Other("anna@server".into(), Box::new(it));
    let met = |version: &str| Update::Met { version: version.into(), built: None };
    // The one that is up to date is not asked for it.
    assert_eq!(window.rt.elements().iter().filter(|it| it.path.ends_with("/renew")).count(), 1);
    let begin = |window: &mut Window| {
        let get = |app: &mut App| app.others.get_mut("anna@server").unwrap().renewal = Some(Renewal::Loading);
        window.rt.update(|app, _| get(app));
        window.settle();
    };
    begin(&mut window);
    assert!(window.shows(texts.renew_loading) && !has(&window, "/renew"));
    // It could not be brought there, so that the user can try it again.
    hear(&mut window, News::Renewed("anna@server".into(), Err(Some(Trouble::Denied))));
    assert!(window.shows(texts.machine_denied) && has(&window, "/renew"));
    begin(&mut window);
    hear(&mut window, News::Renewed("anna@server".into(), Ok(())));
    assert!(window.shows(texts.renew_restarting));
    // The old one answers until it ends.
    hear(&mut window, update(met("0.0.0")));
    assert_eq!(renewal(&window), Some(Renewal::Restarting { gone: false }));
    hear(&mut window, update(Update::Disconnected { reason: "gone".into() }));
    hear(&mut window, update(met(OWN)));
    assert_eq!(renewal(&window), None);
    assert!(window.shows(&texts.renewed.replacen("{}", "server", 1)) && !has(&window, "/renew"));
}

#[test]
fn what_runs_on_a_computer_does_not_end_for_an_update_without_asking() {
    let texts = texts();
    let mut window = Window::sized((1000.0, 1200.0), |app| *app = scene("environments-old"));
    let app = &window.rt.state;
    let mut threads = app.state.threads.keys();
    let thread = *threads.find(|it| app.machine_of(Thing::Thread(**it)) == Some("anna@server")).unwrap();
    let event = Box::new(Update::Event { seq: 2, event: Event::Turn(running(thread, app.now)) });
    window.rt.update(|app, _| app.hear(News::Other("anna@server".into(), event)));
    window.settle();
    window.click("/renew");
    window.settle();
    assert!(window.shows(&texts.renew_title.replacen("{}", "server", 1)));
    assert!(window.shows(&(texts.turns_broken_off)(1)));
    window.click("/buttons/cancel");
    window.settle();
    assert!(window.rt.state.environments.renewing.is_empty());
    assert_eq!(window.rt.state.others.get("anna@server").unwrap().renewal, None);
}

#[test]
fn a_computer_that_does_not_answer_says_why_and_is_tried_again() {
    let texts = texts();
    let mut window = Window::sized((1100.0, 900.0), |app| *app = scene("environments-lost"));
    window.settle();
    let of = |it: &str| it.replace("{}", "laptop");
    assert!(window.shows(&of(texts.host_silent)) && window.shows(&of(texts.try_awake)));
    assert!(window.shows("ssh: connect to host laptop port 22: Connection timed out"));
    window.click("/diagnosis/state/details");
    window.settle();
    assert!(!window.shows(&of(texts.try_awake)));
    window.click("/diagnosis/state/details");
    window.settle();
    window.click("/acts/retry");
    window.settle();
    assert!(window.rt.state.others.get("laptop").unwrap().reach == Reach::Connecting);
    assert!(!window.shows(&of(texts.host_silent)));
    // Tried again in vain, for another reason.
    let reason = "bash: line 1: crucibled: command not found".into();
    let gone = Box::new(Update::Disconnected { reason });
    window.rt.update(|app, _| app.hear(News::Other("laptop".into(), gone)));
    window.settle();
    assert!(window.shows(&of(texts.daemon_silent)));
    assert_eq!(window.rt.state.others.get("laptop").unwrap().tries, 2);
}

#[test]
fn what_another_computer_left_open_waits_for_that_computer() {
    let mut window = Window::new(|app| *app = scene("environments"));
    window.settle();
    let hear = |window: &mut Window, address: &str, update: Update| {
        window.rt.update(|app, _| app.hear(News::Other(address.into(), Box::new(update))));
        window.settle();
    };
    let push = Call::Push { thread: ThreadId::new() };
    hear(&mut window, "laptop", Update::Unanswered { call: Box::new(push), sent: true });
    window.rt.update(|app, _| app.hear(Update::Resumed.into()));
    window.settle();
    assert!(window.rt.state.toasts.entries().is_empty(), "this computer has nothing to do with it");
    hear(&mut window, "laptop", Update::Resumed);
    assert!(window.shows(&texts().was_lost_to.replacen("{}", "laptop", 1)));
}
