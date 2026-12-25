//! A limit that runs out soon, many limits on the card, and what waits for agents.

use super::*;
use crate::overview::Shelf;

fn window(name: &str) -> Window {
    let mut window = Window::sized((1440.0, 1100.0), |app| *app = scene(name));
    window.settle();
    window
}

fn has(window: &Window, end: &str) -> bool {
    window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with(end))
}

fn label(window: &Window, end: &str) -> String {
    let found = window.rt.elements().into_iter().find(|it| !it.exiting && it.path.ends_with(end));
    found.and_then(|it| it.label).map(|it| it.to_string()).unwrap_or_default()
}

#[test]
fn a_limit_that_runs_out_is_told_until_it_starts_over_or_is_put_away() {
    let mut window = window("harbor-ending");
    let said = label(&window, "/said/limit");
    assert!(said.contains(texts().limit_five_hours) && said.contains("12"), "{said}");
    window.rt.update(|app, _| app.settings.shows_used = true);
    window.settle();
    assert!(label(&window, "/said/limit").contains("88"));

    // Put away it is quiet, and another one is told.
    window.press_on("the cross", |it| it.label.as_deref() == Some(texts().quiet_until_reset));
    window.settle();
    assert!(!has(&window, "/said/limit"));
    assert_eq!(window.rt.state.list.quiet_limits.len(), 1);
    window.rt.update(|app, _| {
        let account = app.accounts.iter_mut().find(|it| it.id == "claude").unwrap();
        account.limits[1].used = Some(0.95);
    });
    window.settle();
    assert!(label(&window, "/said/limit").contains(texts().limit_week));

    // A press leads to the page that says more.
    window.click("/said/limit");
    window.settle();
    assert_eq!(window.rt.state.page, Some(crate::settings::Page::Usage));
}

#[test]
fn the_foot_says_what_is_left_and_opens_what_was_put_away() {
    let mut window = window("harbor-ending");
    // The warning already speaks of the other one.
    assert!(has(&window, "/line/level-codex") && !has(&window, "/line/level-claude"));
    window.press_on("the cross", |it| it.label.as_deref() == Some(texts().quiet_until_reset));
    window.settle();
    assert!(has(&window, "/line/level-codex") && has(&window, "/line/level-claude"));
    assert!(label(&window, "/line/level-claude").contains(texts().limit_five_hours));

    assert!(!has(&window, "/settled/heading"));
    window.click("/line/settled");
    window.settle();
    assert!(window.rt.state.list.settled && has(&window, "/settled/heading"));
    window.click("/line/settled");
    window.settle();
    assert!(!has(&window, "/settled/heading"));

    window.click("/line/level-codex");
    window.settle();
    assert_eq!(window.rt.state.page, Some(crate::settings::Page::Usage));
}

#[test]
fn many_limits_are_folded_behind_the_one_with_the_least_left() {
    let mut window = window("harbor-ending");
    assert!(has(&window, "/five_hour") && !has(&window, "/seven_day") && !has(&window, "/seven_day_opus"));
    window.click("/shown/five_hour");
    window.settle();
    assert!(["five_hour", "seven_day", "seven_day_opus"].iter().all(|it| has(&window, &format!("/{it}"))));
    window.press_on("the heading", |it| {
        it.path.ends_with("/folds") && it.label.as_deref() == Some(texts().usage_limits)
    });
    window.settle();
    assert!(!has(&window, "/seven_day"));
}

#[test]
fn a_thread_waits_for_the_agents_that_still_work_for_it() {
    let window = window("harbor-expects");
    let app = &window.rt.state;
    let mut all = app.state.threads.values();
    let waits = all.find(|it| it.title == "Sync offline edits on reconnect").unwrap();
    let (end, elements) = (format!("/{}", waits.id), window.rt.elements());
    let row = elements.iter().find(|it| it.role == "treeitem" && it.path.ends_with(&end)).expect("its row");
    let said = row.label.as_deref().unwrap_or_default();
    assert!(said.contains(texts().expects_agents), "{said}");
}

#[test]
fn the_card_is_there_from_the_start_only_where_that_is_wanted() {
    let mut window = window("harbor");
    assert!(has(&window, "/info"));
    window.rt.update(|app, _| app.settings.opens_details = false);
    window.settle();
    assert!(!has(&window, "/info"));
    window.rt.update(|app, _| app.toggle_info());
    window.settle();
    assert!(has(&window, "/info"));
}

#[test]
fn a_thread_dragged_onto_a_shelf_is_put_away() {
    let mut window = window("harbor");
    let app = &window.rt.state;
    let rests = |it: &&&crucible_proto::Thread| {
        overview::shelf(app, it) == Shelf::Active && Some(it.id) != app.open && app.can_snooze(it.id)
    };
    let id = overview::listed(app).iter().find(rests).unwrap().id;
    assert!(!has(&window, "/put-away"));
    window.hold(&format!("/{id}"));
    window.drop_and("/snooze-here", 0.5, |window| {
        assert!(window.shows(texts().snooze_here) && window.shows(texts().settle_here));
    });
    window.settle();
    // Until when is still to be said.
    assert!(window.rt.state.list.menu.is_some_and(|it| it.0 == id));
    assert!(window.rt.state.list.submenu.is_some());
}
