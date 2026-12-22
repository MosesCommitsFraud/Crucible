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
fn the_effort_can_be_shown_as_bars() {
    let mut window = Window::new(|app| {
        *app = scene("new");
        app.settings.effort_bars = true;
    });
    let has = |window: &Window, end: &str| {
        window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with(end))
    };
    window.rt.update(|app, _| app.setup.effort = Some("high".into()));
    window.settle();
    assert!(has(&window, "/effort-sign") && !has(&window, "/picker-trigger/#0/effort"));
    window.rt.update(|app, _| app.settings.effort_bars = false);
    window.settle();
    assert!(!has(&window, "/effort-sign") && has(&window, "/picker-trigger/#0/effort"));
}
