//! The areas that projects are put into.

use super::*;
use crate::sidebar::rail_states;

fn window(name: &'static str) -> Window {
    let mut window = Window::sized(SIZE, |app| *app = scene(name));
    window.settle();
    window
}

fn has(window: &Window, end: &str) -> bool {
    window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with(end))
}

fn named(window: &Window, name: &str) -> ProjectId {
    overview::projects(&window.rt.state).iter().find(|it| it.name == name).expect(name).id
}

/// The names of the projects in the bar.
fn bar(window: &Window) -> Vec<String> {
    let app = &window.rt.state;
    let mut all: Vec<_> =
        app.state.projects.values().filter(|it| has(window, &format!("/projects/{}", it.id))).collect();
    all.sort_by(|a, b| a.name.cmp(&b.name));
    all.into_iter().map(|it| it.name.clone()).collect()
}

#[test]
fn an_area_shows_only_its_projects() {
    let mut window = window("harbor-areas");
    let own = bar(&window);
    assert!(!own.is_empty() && own.iter().all(|it| it.starts_with("harbor")), "{own:?}");
    let app = &window.rt.state;
    let inside = |it: &&Thread| it.project.is_some_and(|it| app.area_has(it));
    assert!(!overview::listed(app).is_empty() && overview::listed(app).iter().all(inside));

    window.click("/areas/area-1");
    window.settle();
    let others = bar(&window);
    assert!(!others.is_empty() && others.iter().all(|it| !it.starts_with("harbor")), "{others:?}");

    window.click("/areas/area-all");
    window.settle();
    assert_eq!(bar(&window).len(), own.len() + others.len());
}

#[test]
fn an_area_without_projects_is_empty_and_what_is_added_belongs_to_it() {
    let mut window = window("harbor-areas");
    window.rt.update(|app, _| {
        app.areas.all.push(crate::areas::Area { name: "Later".into(), ..Default::default() });
        app.choose_area(Some("Later".into()));
    });
    window.settle();
    assert!(bar(&window).is_empty() && overview::listed(&window.rt.state).is_empty());
    let harbor = named(&window, "harbor");
    window.rt.update(|app, _| app.added_to_area(harbor));
    window.settle();
    assert_eq!(bar(&window), ["harbor"]);
    // It is in no other one any more.
    assert!(!window.rt.state.areas.all[0].projects.contains(&harbor));
}

#[test]
fn what_is_opened_elsewhere_leads_to_its_area() {
    let mut window = window("harbor-areas");
    let other = {
        let app = &window.rt.state;
        let mut all = app.state.threads.values();
        all.find(|it| it.project.is_some_and(|it| !app.area_has(it))).expect("another area has threads").id
    };
    window.rt.update(|app, _| app.open(other));
    window.settle();
    assert_eq!(window.rt.state.areas.chosen.as_deref(), Some("Studio"));
}

#[test]
fn an_area_is_named_and_taken_away_again() {
    let mut window = window("harbor");
    assert!(!has(&window, "/full/areas"), "nothing is there until it is wanted");
    let harbor = named(&window, "harbor");
    window.rt.update(|app, tx| app.name_area(None, Some(harbor), tx));
    window.settle();
    window.press(Key::Text("Work".into()));
    window.settle();
    window.press(Key::Enter);
    window.settle();
    assert!(has(&window, "/areas/area-0"));
    let app = &window.rt.state;
    assert!(app.areas.all[0].name == "Work" && app.areas.all[0].projects.contains(&harbor));
    // It is kept for the next window.
    let kept = serde_json::to_value(app.kept()).unwrap();
    assert_eq!(kept["areas"][0]["name"], "Work");

    window.rt.update(|app, _| app.choose_area(Some("Work".into())));
    window.settle();
    assert_eq!(bar(&window), ["harbor"]);
    assert!(rail_states(&window.rt.state).len() > 1, "the others are still there");
    window.rt.update(|app, _| app.open_areas(Some("Work".into()), rune::PointerPress { x: 90.0, y: 90.0 }));
    window.settle();
    window.press_on("remove", |it| it.label.as_deref() == Some(texts().remove_area));
    window.settle();
    assert!(!has(&window, "/full/areas") && bar(&window).len() > 1);
}
