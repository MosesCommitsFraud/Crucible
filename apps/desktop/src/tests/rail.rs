//! The bar with the projects at the left of the window.

use super::*;
use crate::overview::Status;
use crate::sidebar::rail_states;

fn harbor() -> Window {
    let mut window = Window::sized(SIZE, |app| {
        *app = scene("harbor");
        let id = titled(app, "Sync offline edits on reconnect").id;
        app.open(id);
    });
    window.settle();
    window
}

fn has(window: &Window, end: &str) -> bool {
    window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with(end))
}

fn named(window: &Window, name: &str) -> ProjectId {
    overview::projects(&window.rt.state).iter().find(|it| it.name == name).expect(name).id
}

#[test]
fn a_project_of_the_bar_shows_its_threads_alone() {
    let mut window = harbor();
    let (harbor, api) = (named(&window, "harbor"), named(&window, "harbor-api"));
    let before = window.rt.state.open;
    // All projects are there at first, each with its name above its threads.
    assert!(has(&window, &format!("/{harbor}/heading")) && has(&window, &format!("/{api}/heading")));

    window.click(&format!("/projects/{api}"));
    window.settle();
    let app = &window.rt.state;
    assert_eq!(app.railed(), Some(api));
    // The thread that was open belongs to another one.
    assert_ne!(app.open, before);
    assert!(!has(&window, &format!("/{api}/heading")) && !has(&window, &format!("/{harbor}/heading")));
    assert!(window.shows("Rate limit the public search endpoint"));
    assert!(overview::listed(app).iter().all(|it| it.project == Some(api)));

    // Whoever goes back comes to the thread that was open last.
    window.click(&format!("/projects/{harbor}"));
    window.settle();
    assert_eq!((window.rt.state.railed(), window.rt.state.open), (Some(harbor), before));
    window.click("/head/home");
    window.settle();
    assert_eq!((window.rt.state.railed(), window.rt.state.open), (None, before));
    assert!(has(&window, &format!("/{api}/heading")));
}

#[test]
fn the_bar_follows_what_is_opened() {
    let mut window = harbor();
    let (harbor, api) = (named(&window, "harbor"), named(&window, "harbor-api"));
    window.rt.update(|app, _| app.go_in_rail(Some(harbor)));
    let other = titled(&window.rt.state, "Rate limit the public search endpoint").id;
    window.rt.update(|app, _| app.open(other));
    window.settle();
    assert_eq!((window.rt.state.railed(), window.rt.state.open), (Some(api), Some(other)));
    window.rt.update(|app, _| app.new_thread(Some(harbor)));
    window.settle();
    assert_eq!(window.rt.state.railed(), Some(harbor));
    // While all of them are shown it stays that way.
    window.rt.update(|app, _| app.go_in_rail(None));
    window.rt.update(|app, _| app.open(other));
    assert_eq!(window.rt.state.railed(), None);
}

#[test]
fn the_bar_stays_while_the_list_is_hidden() {
    let mut window = harbor();
    let api = named(&window, "harbor-api");
    window.command('b');
    window.settle();
    assert!(!has(&window, "/window/sidebar") && has(&window, "/window/rail"));
    window.click(&format!("/projects/{api}"));
    window.settle();
    assert_eq!(window.rt.state.railed(), Some(api));
    assert!(!has(&window, "/window/sidebar"));
    // Its own buttons lead to everything that is not about a project.
    window.click("/rail/places/ways/settings");
    window.settle();
    assert!(window.rt.state.page.is_some());

    // Without the bar everything is where it was before.
    window.rt.update(|app, _| (app.page, app.settings.rail, app.sidebar) = (None, false, true));
    window.settle();
    assert!(!has(&window, "/window/rail") && has(&window, "/foot/ways/settings"));
    assert!(has(&window, "/tools/scope-trigger/scope"));
}

#[test]
fn a_step_goes_from_all_projects_to_the_first_and_around() {
    let mut window = harbor();
    let step = |window: &mut Window, down| {
        window.rt.update(|app, tx| app.step_project(down, tx));
        window.settle();
        window.rt.state.railed()
    };
    let count = window.rt.state.state.projects.len();
    let first = step(&mut window, true);
    assert!(first.is_some());
    assert_eq!(step(&mut window, false), None);
    let mut seen: Vec<_> = (0..count).map(|_| step(&mut window, true)).collect();
    assert_eq!(seen[0], first);
    seen.dedup();
    assert!(seen.len() == count && seen.iter().all(Option::is_some));
    assert_eq!(step(&mut window, true), None);
}

#[test]
fn a_tile_says_what_is_most_important_in_its_project() {
    let window = harbor();
    let states = rail_states(&window.rt.state);
    let of = |name: &str| states.get(&named(&window, name)).and_then(|it| it.state);
    // One waits, one failed. The one that waits counts.
    assert_eq!(of("harbor-api"), Some(Status::Permission));
    assert!(matches!(of("fieldnotes"), Some(Status::Idle(_))));
    // Work goes on around the tile, whatever else there is to say.
    let light = |name: &str| has(&window, &format!("/projects/{}/works", named(&window, name)));
    assert!(light("harbor") && !light("fieldnotes"));
    assert_eq!(states[&named(&window, "harbor")].state, None);
    let path = format!("/projects/{}/badge", named(&window, "harbor-api"));
    assert!(has(&window, &path));
    let label = window
        .rt
        .elements()
        .into_iter()
        .find(|it| path.starts_with("/projects") && it.path.ends_with(path.trim_end_matches("/badge")));
    let label = label.and_then(|it| it.label).unwrap_or_default();
    assert_eq!(label, format!("harbor-api, {}", texts().status_permission));
}

#[test]
fn the_bar_scrolls_to_the_project_the_keyboard_goes_to() {
    let mut window = Window::sized(crate::settings::SMALLEST, |app| {
        *app = scene("harbor");
        let one = app.state.projects.values().next().unwrap().clone();
        for number in 0..24 {
            let id = ProjectId::new();
            let name = format!("project {number}");
            app.state.projects.insert(id, crucible_proto::Project { id, name, ..one.clone() });
        }
    });
    window.settle();
    // Once through all of them, and on from the last to the first.
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..window.rt.state.state.projects.len() + 2 {
        window.rt.key(KeyEvent { key: Key::Down, mods: Mods { cmd: true, alt: true, ..Mods::default() } });
        window.settle();
        let Some(to) = window.rt.state.railed() else { continue };
        seen.insert(to);
        let room = window.rect("projects", |it| it.path.ends_with("/places/projects"));
        let tile = window.rect("tile", |it| it.path.ends_with(&format!("/projects/{to}")));
        let inside = tile[1] >= room[1] - 0.5 && tile[1] + tile[3] <= room[1] + room[3] + 0.5;
        assert!(inside, "{tile:?} in {room:?}");
    }
    assert_eq!(seen.len(), window.rt.state.state.projects.len());
}

#[test]
fn a_thread_is_pinned_within_its_project() {
    let mut window = harbor();
    let (harbor, api) = (named(&window, "harbor"), named(&window, "harbor-api"));
    let pinned = titled(&window.rt.state, "Export notes as CSV").id;
    let first = |window: &Window, project| folder_of(&window.rt.state, project).shown[0].id;
    // Among all projects it is the first in its folder, and there is no place for pinned ones above them.
    assert_eq!(first(&window, harbor), pinned);
    assert!(has(&window, &format!("/{harbor}/rows/{pinned}/{pinned}/top/pinned")));
    assert!(!has(&window, "/threads/pinned"));
    // Another project does not show it.
    window.click(&format!("/projects/{api}"));
    window.settle();
    assert!(!window.shows("Export notes as CSV"));
    // Its own shows it first, and does not say which project it is from.
    window.click(&format!("/projects/{harbor}"));
    window.settle();
    assert_eq!(overview::listed(&window.rt.state)[0].id, pinned);
    assert!(
        !window
            .rt
            .elements()
            .iter()
            .any(|it| { it.path.contains(&pinned.to_string()) && it.text.as_deref() == Some("harbor") })
    );
}
