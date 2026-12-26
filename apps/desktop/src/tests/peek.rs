//! What a number in a text stands for, and what is shown of it under the pointer.

use crucible_kit::Link as Mentioned;
use rune::Tx;

use super::*;

const AT: [f32; 4] = [600.0, 400.0, 30.0, 20.0];

fn card(window: &Window, end: &str) -> Option<String> {
    let elements = window.rt.elements();
    let found = elements.iter().find(|it| {
        !it.exiting && it.path.contains("/number-card") && it.path.ends_with(end) && it.text.is_some()
    });
    found.and_then(|it| it.text.as_ref()).map(|it| it.to_string())
}

fn number(said: &str) -> Option<(Mentioned, [f32; 4])> {
    Some((Mentioned::Number(said.into()), AT))
}

#[test]
fn a_number_shows_what_it_stands_for_once_the_pointer_rests() {
    let mut window = Window::new(|app| *app = scene("harbor-number"));
    window.settle();
    assert_eq!(card(&window, "/title").as_deref(), Some("Fix the flaky checkout test"));
    let now = window.rt.state.now;
    window.rt.update(move |app, tx: &mut Tx| {
        app.clock = || 0;
        app.hover_link(number("#44"), tx);
        app.keep_peek(199, tx);
        app.now = now;
    });
    window.frame();
    assert_eq!(card(&window, "/title"), None, "passing over shows nothing");
    window.rt.update(|app, tx| app.keep_peek(200, tx));
    window.settle();
    assert_eq!(card(&window, "/title").as_deref(), Some("Notes typed offline are lost on reload"));
    window.rt.update(|app, tx| app.hover_link(None, tx));
    window.settle();
    assert_eq!(card(&window, "/title"), None);
}

#[test]
fn what_the_card_says_keeps_away_from_its_edge() {
    let mut window = Window::new(|app| *app = scene("harbor-number-full"));
    window.settle();
    let elements = window.rt.elements();
    let of_card = || elements.iter().filter(|it| !it.exiting && it.path.contains("/number-card"));
    let right = |it: &rune::ElementInfo| it.rect[0] + it.rect[2];
    let edge = of_card().map(right).fold(0.0, f32::max);
    let words = of_card().filter(|it| it.text.is_some()).map(right).fold(0.0, f32::max);
    assert!(words > 0.0 && words <= edge - 12.0, "{words} of {edge}");
}

#[test]
fn a_number_leads_to_its_page() {
    let mut app = scene("harbor-number");
    let address = |app: &App, said: &str| app.number_address(said).unwrap_or_default();
    assert!(address(&app, "#41").ends_with("/pull/41"));
    // What nobody knows here is an issue at first, from which the server leads on.
    assert_eq!(address(&app, "#9"), "https://github.harbor.test/harbor-notes/harbor/issues/9");
    assert_eq!(address(&app, "a/b#9"), "https://github.harbor.test/a/b/issues/9");
    app.follow_link(Mentioned::Number("#44".into()), &mut Tx::default());
    assert!(app.issues.viewing.is_some_and(|it| it.1 == 44) && app.peek.is_none());
    // Without a server of repositories a number is only a number.
    let project = app.project().unwrap();
    app.repositories.remove(&project);
    app.leave_board();
    assert_eq!(app.project(), Some(project));
    assert!(!app.has_numbers());
}

#[test]
fn a_thread_names_all_its_pull_requests_and_who_works_in_it() {
    let mut window = Window::new(|app| *app = scene("harbor-links"));
    window.settle();
    let open = window.rt.state.open.unwrap();
    let row = format!("/{open}/");
    let has = |part: &str| {
        let elements = window.rt.elements();
        elements.iter().any(|it| !it.exiting && it.path.contains(&row) && it.path.contains(part))
    };
    // The one that is still open by its number, the other one counted.
    assert!(has("/pull-42") && !has("/pull-38"));
    let more =
        window.rt.elements().into_iter().find(|it| it.path.contains(&row) && it.path.ends_with("/more"));
    assert_eq!(more.and_then(|it| it.label), Some(format!("{}: 2", texts().linked_pulls).into()));
    assert!(has("/agent"));
}
