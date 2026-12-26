//! Projects that are the same repository are one.

use crucible_client::Update;
use crucible_proto::{Event, Load, ProjectId, Repository};
use rune::Key;

use super::{Window, scene, texts};
use crate::alike::Rule;
use crate::app::App;
use crate::demo::joined;
use crate::environments::balance::Spread;
use crate::link::News;
use crate::others::{Reach, Thing};
use crate::overview::{self, Shelf};
use crate::settings::Page;
use crate::sure::Doubt;

fn ready() -> (App, ProjectId, ProjectId) {
    let mut app = App::new();
    let (here, there) = joined::joined(&mut app);
    (app, here, there)
}

fn learn(app: &mut App, project: ProjectId, home: &str, within: &str) {
    let repository = Repository {
        branch: None,
        branches: Vec::new(),
        servers: Vec::new(),
        usual: None,
        home: Some(home.into()),
        within: Some(within.into()),
        address: None,
    };
    app.hear(News::Repository(project, Some(repository), false));
}

#[test]
fn the_same_repository_on_two_computers_is_one_folder_with_the_threads_of_both() {
    let (mut app, here, there) = ready();
    let folders = |app: &App| overview::groups(app).iter().map(|it| it.id).collect::<Vec<_>>();
    assert!(folders(&app).contains(&here) && !folders(&app).contains(&there));
    let of = |app: &App, id| overview::of_project(app, id).iter().map(|it| it.project).collect::<Vec<_>>();
    assert!(of(&app, here).contains(&Some(here)) && of(&app, here).contains(&Some(there)));
    // The list shows both if it is limited to either.
    app.limit_to(vec![there]);
    assert_eq!(app.scoped(), [here]);
    assert!(app.limits().has_project(Some(here)) && app.limits().has_project(Some(there)));
    app.limit_to(Vec::new());
    app.settings.joins_projects = false;
    assert!(folders(&app).contains(&there));
    assert!(!of(&app, here).contains(&Some(there)));
}

#[test]
fn a_project_can_be_kept_apart_or_joined_by_its_folder_only() {
    let (mut app, here, there) = ready();
    assert!(app.is_same(here, there));
    app.choose_rule(there, Some(Rule::Apart));
    assert!(!app.is_same(here, there));
    app.choose_rule(there, None);
    learn(&mut app, there, "GitHub.com/Example/crucible", "apps/web");
    assert!(app.is_same(here, there), "a server does not tell capitals apart");
    app.choose_rule(here, Some(Rule::Path));
    app.choose_rule(there, Some(Rule::Path));
    assert!(!app.is_same(here, there));
    learn(&mut app, here, "github.com/example/crucible", "apps/web");
    assert!(app.is_same(here, there));
    // Both may also be on this computer, and both rules outlive the switch for all.
    app.settings.joins_projects = false;
    assert!(app.is_same(here, there));
}

#[test]
fn a_new_thread_starts_on_the_computer_where_the_user_is() {
    let (mut app, here, there) = ready();
    app.new_thread(Some(here));
    assert_eq!(app.starts_in(there), here);
    app.new_thread(Some(there));
    assert_eq!(app.starts_in(here), there);
    assert_eq!(app.places_of(here), [here, there], "this computer comes first");
    // A thread that is open counts as well.
    let thread = app.state.threads.values().find(|it| it.project == Some(there)).unwrap().id;
    app.open(thread);
    assert_eq!(app.starts_in(here), there);
}

#[test]
fn a_folder_of_several_is_called_as_the_user_named_one_of_them() {
    let (mut app, here, there) = ready();
    let title = |app: &App| app.title_of(&app.state.projects[&here]);
    assert_eq!(title(&app), "example/crucible");
    app.state.projects.get_mut(&there).unwrap().name = "Workshop".into();
    assert_eq!(title(&app), "Workshop");
    app.settings.joins_projects = false;
    assert_eq!(title(&app), "crucible");
}

#[test]
fn a_folder_that_was_folded_stays_so_until_all_of_it_is_unfolded() {
    let (mut app, here, there) = ready();
    app.fold_project(there, true);
    assert!(app.is_folded(here));
    app.fold_project(here, false);
    assert!(!app.is_folded(there) && app.list.closed.is_empty());
}

#[test]
fn the_computer_of_a_new_thread_is_chosen_below_the_field() {
    let mut window = Window::sized((1280.0, 820.0), |app| *app = scene("joined-new"));
    window.settle();
    let there = window.rt.state.places_of(window.rt.state.project().unwrap())[1];
    window.press_on("the computer", |it| it.path.ends_with("/run-on"));
    window.settle();
    assert!(window.shows(texts().run_on));
    window.click(&format!("/run-on-{there}"));
    window.settle();
    let app = &window.rt.state;
    assert_eq!((app.project(), app.choosing_place), (Some(there), None));
    assert!(app.wished, "it does not move to another computer by itself");
}

#[test]
fn the_computer_of_a_new_thread_can_be_left_to_crucible() {
    let mut window = Window::sized((1280.0, 820.0), |app| *app = scene("joined-auto"));
    window.settle();
    let spread = |window: &Window| window.rt.state.environments.spread;
    let [here, there] = window.rt.state.places_of(window.rt.state.project().unwrap())[..] else { panic!() };
    // The server had more room.
    assert_eq!((window.rt.state.project(), spread(&window)), (Some(there), Spread::Yes));
    assert!(window.shows(texts().balance_auto));
    window.click(&format!("/run-on-{here}"));
    window.settle();
    assert_eq!((window.rt.state.project(), spread(&window)), (Some(here), Spread::No));
    assert!(!window.shows(texts().balance_auto));

    // The model that was chosen meanwhile does not keep it here if the user asks for it.
    window.press_on("the computer", |it| it.path.ends_with("/run-on"));
    window.settle();
    window.click("/run-on-auto");
    window.settle();
    assert!(window.shows(texts().balance_looking));
    let load = |cpu| Load { cpus: 8, cpu, memory_used: 20, memory_total: 100, ..Load::default() };
    window.rt.update(|app, _| {
        for address in app.others.all.iter().map(|it| it.address.clone()).collect::<Vec<_>>() {
            app.hear(News::OtherLoad(address, Ok(load(10))));
        }
        app.hear(News::Load(Ok(load(80))));
    });
    window.settle();
    assert_eq!((window.rt.state.project(), spread(&window)), (Some(there), Spread::Yes));

    // None has room.
    window.rt.update(|app, _| {
        app.balance_again();
        for address in app.others.all.iter().map(|it| it.address.clone()).collect::<Vec<_>>() {
            app.hear(News::OtherLoad(address, Ok(load(99))));
        }
        app.hear(News::Load(Ok(load(99))));
    });
    window.settle();
    assert!(spread(&window) == Spread::Nowhere && window.shows(texts().balance_nowhere));
}

#[test]
fn the_rule_of_each_place_is_on_the_page_of_the_project() {
    let mut window = Window::sized((1280.0, 2600.0), |app| *app = scene("joined-settings"));
    window.settle();
    let texts = texts();
    assert!(window.shows(texts.checkouts) && window.shows("/srv/code/api"));
    let usual = texts.rule_default.replacen("{}", texts.by_repository, 1);
    assert!(window.shows(&usual));
}

#[test]
fn a_checkout_is_removed_in_its_own_row_once_the_user_is_sure() {
    let mut window = Window::sized((1280.0, 2600.0), |app| *app = scene("joined-settings"));
    window.settle();
    let there = window.rt.state.state.projects.values().find(|it| it.root == "/srv/code/api").unwrap().id;
    let (doubt, row) = (Doubt::Project(there), there.to_string());
    // Its threads would have nowhere to be.
    assert!(!window.rt.state.is_empty(there));
    window.press_on("remove", |it| it.path.contains(&row) && it.path.ends_with("/remove"));
    window.settle();
    assert_eq!(window.rt.state.doubt, None);
    window.rt.update(move |app, _| {
        app.state.threads.values_mut().filter(|it| it.project == Some(there)).for_each(|it| {
            it.state = crucible_proto::ThreadState::Archived;
        });
    });
    window.settle();
    window.press_on("remove", |it| it.path.contains(&row) && it.path.ends_with("/remove"));
    window.settle();
    assert_eq!(window.rt.state.doubt, Some(doubt));
    let name = &window.rt.state.state.projects[&there].name;
    assert!(window.shows(&texts().remove_checkout_named.replacen("{}", name, 1)));
    assert!(window.shows(texts().remove_checkout_why));
    window.press(Key::Escape);
    window.settle();
    assert_eq!(window.rt.state.doubt, None);
    // Nothing is asked about one that is gone.
    window.rt.update(move |app, _| {
        app.remove_project(there);
        app.hear(Update::Event { seq: 90, event: Event::ProjectRemoved(there) }.into());
    });
    assert_eq!(window.rt.state.doubt, None);
}

#[test]
fn the_list_shows_only_some_computers() {
    let (app, here, there) = ready();
    let server = app.home_of(Thing::Project(there));
    let mut window = Window::sized((1280.0, 800.0), move |it| *it = app);
    window.settle();
    let homes = |window: &Window| {
        let app = &window.rt.state;
        let mut homes: Vec<_> = overview::threads(app, Shelf::Active)
            .iter()
            .map(|it| app.home_of(Thing::Thread(it.id)))
            .collect();
        homes.sort();
        homes.dedup();
        homes
    };
    assert_eq!(homes(&window), [None, server.clone()]);
    window.rt.update(move |app, _| app.limit_to(vec![here]));
    window.settle();
    window.click("/tools/scope-trigger/scope");
    window.settle();
    // Nothing is chosen by the key that unfolds the computers.
    window.click("/filter/computers");
    window.settle();
    assert!(window.shows(texts().all_environments) && window.rt.state.list.scope.is_some());
    window.click("/homes/computer-1/take");
    window.settle();
    assert_eq!(homes(&window), [None]);
    let name = window.rt.state.name_of(&None);
    assert!(window.rt.elements().iter().any(|it| it.path.ends_with("/tools/scope-trigger/scope/limited")));
    assert!(window.shows(&name));
    assert_eq!(window.rt.state.scoped(), [here], "it is also on the other one");

    // Without any computer it says so, and leads back.
    window.click("/homes/computer-0/take");
    window.settle();
    window.click("/homes/computer-2/take");
    window.settle();
    assert!(homes(&window).is_empty() && window.shows(texts().no_environments));
    window.press(Key::Escape);
    window.rt.update(|app, _| app.limit_to(Vec::new()));
    window.settle();
    assert!(window.shows(texts().no_threads_there));
    window.click("/empty/all-environments");
    window.settle();
    assert_eq!(homes(&window), [None, server]);
}

#[test]
fn a_new_thread_starts_where_the_list_looks() {
    let (mut app, here, there) = ready();
    app.new_thread(Some(here));
    assert_eq!(app.starts_in(here), here);
    app.limit_to(vec![here]);
    app.leave_out(vec![None]);
    assert_eq!((app.starts_in(here), app.place()), (there, Some(there)));
    // One that is only here is not chosen any more, and not offered.
    app.leave_out(Vec::new());
    let only = app.state.projects.keys().copied().find(|it| app.alike(*it).len() == 1).unwrap();
    app.limit_to(vec![only]);
    app.leave_out(vec![app.home_of(Thing::Project(only))]);
    assert!(app.scoped().is_empty() && !app.lists_project(only));
}

#[test]
fn a_project_is_pinned_and_set_from_the_filter() {
    let (app, ..) = ready();
    let mut window = Window::sized((1280.0, 800.0), move |it| *it = app);
    window.settle();
    window.click("/tools/scope-trigger/scope");
    window.settle();
    let has = |window: &Window, end: &str| window.rt.elements().iter().any(|it| it.path.ends_with(end));
    // The one that is also on another computer says so.
    let all = window.rt.elements();
    let line = all
        .iter()
        .find_map(|it| {
            it.path.strip_suffix("/badge")?.rsplit('/').next().filter(|it| it.starts_with("scope-"))
        })
        .unwrap()
        .to_owned();
    let at: usize = line.strip_prefix("scope-").unwrap().parse().unwrap();
    let act = |act: &str| format!("/{line}/acts/{act}");
    assert!(!has(&window, &act("pin")) && !has(&window, &act("settings")));
    // The line of all projects is the one it starts at.
    for _ in 1..at {
        window.press(Key::Down);
    }
    window.settle();
    assert!(has(&window, &act("pin")) && has(&window, &act("settings")));
    window.press(Key::ContextMenu);
    window.settle();
    assert_eq!(window.rt.state.page, Some(Page::Projects));
    assert!(window.rt.state.list.scope.is_none());
}

#[test]
fn a_thread_that_works_on_a_lost_computer_says_so() {
    let (mut app, _, there) = ready();
    let id = app.state.threads.values().find(|it| it.project == Some(there)).unwrap().id;
    let known = app.state.turns.values().next().expect("somebody worked").clone();
    let turn = crucible_proto::Turn {
        id: crucible_proto::TurnId::new(),
        thread: id,
        state: crucible_proto::TurnState::Running,
        ended: None,
        ..known
    };
    app.state.turns.insert(id, turn);
    app.state.requests.retain(|_, it| it.thread != id);
    // In a narrow list it only has a sign for that.
    app.list.edge.wide = Some(360.0);
    let mut window = Window::sized((1280.0, 800.0), move |it| *it = app);
    window.settle();
    let home = window.rt.state.home_of(Thing::Thread(id)).unwrap();
    let says = |window: &Window, said: &str| {
        let word =
            |it: &rune::ElementInfo| it.path.contains(&format!("/{id}/")) && it.path.ends_with("/word");
        window.rt.elements().iter().any(word) && window.shows(said)
    };
    window.rt.update(|app, _| app.others.get_mut(&home).unwrap().reach = Reach::Connecting);
    window.settle();
    assert!(!says(&window, texts().connects_again), "it may be back in a moment");
    window.rt.state.away.values_mut().for_each(|it| it.since -= 2_000);
    for (reach, said) in
        [(Reach::Connecting, texts().connects_again), (Reach::Lost(String::new()), texts().host_offline)]
    {
        window.rt.update(|app, _| app.others.get_mut(&home).unwrap().reach = reach);
        window.settle();
        assert!(says(&window, said), "{said}");
    }
    window.rt.update(|app, _| app.others.get_mut(&home).unwrap().reach = Reach::Connected);
    window.settle();
    assert!(!says(&window, texts().host_offline));
}

#[test]
fn another_computer_has_its_own_name_in_the_palette() {
    let (mut app, here, there) = ready();
    let server = app.machine_of(Thing::Project(there)).unwrap().to_owned();
    app.change_own(&Some(server.as_str().into()), |it| it.name = Some("Workshop".into()));
    let mut window = Window::sized((1280.0, 800.0), move |it| *it = app);
    window.rt.update(|app, tx| app.open_palette(None, tx));
    window.settle();
    assert_ne!(here, there);
    assert!(window.shows("Workshop") && !window.shows(&server));
}
