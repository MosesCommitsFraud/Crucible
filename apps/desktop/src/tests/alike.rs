//! Projects that are the same repository are one.

use crucible_proto::{Load, ProjectId, Repository};

use super::{Window, scene, texts};
use crate::alike::Rule;
use crate::app::App;
use crate::demo::joined;
use crate::environments::balance::Spread;
use crate::link::News;
use crate::overview;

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
