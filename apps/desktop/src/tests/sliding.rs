//! The sides of the window open and close at once, or slide.

use super::*;

fn sidebar(window: &Window) -> Option<f32> {
    let elements = window.rt.elements();
    elements.iter().find(|it| it.path.ends_with("/sidebar-place")).map(|it| it.rect[2])
}

#[test]
fn the_sidebar_is_gone_at_once_unless_it_is_to_slide() {
    let mut window = Window::new(|app| *app = scene("new"));
    window.click("/toggle");
    window.frame();
    assert!(sidebar(&window).is_none() && !window.shows("Crucible"), "nothing stays behind");

    window.rt.update(|app, _| app.settings.slides = 400);
    window.click("/toggle");
    window.settle();
    let whole = sidebar(&window).unwrap();
    assert!(whole > 200.0);
    window.click("/toggle");
    for _ in 0..6 {
        window.frame();
    }
    let on_its_way = sidebar(&window).unwrap();
    assert!(on_its_way > 0.0 && on_its_way < whole, "{on_its_way} of {whole}");
    window.settle();
    assert_eq!(sidebar(&window), Some(0.0));

    // Whoever drags an edge is followed at once, also while something slides.
    window.click("/toggle");
    window.rt.update(|app, _| app.list.edge.wide = Some(300.0));
    window.frame();
    window.frame();
    assert_eq!(sidebar(&window), Some(300.0));
}

#[test]
fn a_gauge_shows_the_effort_also_where_there_is_no_room_for_its_name() {
    for (wide, named) in [(1340.0, true), (780.0, false)] {
        let mut window = Window::sized((wide, 480.0), |app| *app = scene("harbor-failed"));
        window.settle();
        let elements = window.rt.elements();
        let has = |end: &str| elements.iter().any(|it| !it.exiting && it.path.ends_with(end));
        assert!(has("/effort-trigger"), "at {wide}");
        let said =
            |it: &rune::ElementInfo| it.path.contains("/effort-trigger/") && it.path.ends_with("/said");
        assert_eq!(elements.iter().any(said), named, "at {wide}");
    }
}
