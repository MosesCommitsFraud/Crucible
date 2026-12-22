//! Ports of other computers, in the card of a thread and in the palette.

use super::{Window, scene, texts};
use crate::link::News;
use crucible_client::ssh::Trouble;

#[test]
fn a_server_elsewhere_is_reached_from_here_when_the_user_wants_it() {
    let mut window = Window::new(|app| {
        *app = scene("ports");
        app.language = rune::system_languages().first().cloned();
    });
    window.settle();
    let texts = texts();
    assert!(window.shows("localhost:5173") && window.shows("localhost:5432"));
    window.click("/program-2-5432/cable");
    window.settle();
    let of = window.rt.state.ports_of().unwrap();
    assert!(window.rt.state.forwards.is_opening(&of, 5432));
    let news = News::Forwarded(of.clone(), 5432, Err(Trouble::Denied.into()));
    window.rt.update(|app, _| app.hear(news));
    window.settle();
    assert!(window.shows(&texts.port_failed.replacen("{}", "5432", 1)));
    assert!(window.rt.state.forwards.get(&of, 5432).is_none());
    // Pressed again it ends.
    window.click("/b2-5173/cable");
    window.settle();
    assert!(window.rt.state.forwards.all.is_empty());
}

#[test]
fn a_number_in_the_palette_becomes_a_port() {
    let mut window = Window::new(|app| *app = scene("ports-palette"));
    window.settle();
    let texts = texts();
    let of = window.rt.state.ports_of().unwrap();
    let name = window.rt.state.name_of(&Some(of.clone()));
    assert!(window.shows(texts.ports_there));
    assert!(window.shows(&texts.port_forward.replacen("{}", "5432", 1)), "what the thread serves is offered");
    window.rt.update(|app, _| {
        if let Some(palette) = &mut app.palette {
            palette.search = rune::TextEdit::new("8080");
        }
    });
    window.settle();
    let title = texts.port_forward_from.replace("{port}", "8080").replace("{name}", &name);
    assert!(window.shows(&title));
    let known = window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with("/entries/port-5173"));
    assert!(!known, "what does not fit the number is left out");
    window.click(&format!("/port-8080-{of}"));
    window.settle();
    assert!(window.rt.state.forwards.is_opening(&of, 8080) && window.rt.state.palette.is_none());
}
