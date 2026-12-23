//! Threads that are dragged out of the list and the palette.

use super::*;
use crate::field::chips;
use crate::overview::Grouping;

fn shown() -> Window {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor"));
    window.settle();
    window.rt.update(|app, _| *app.draft_mut() = TextEdit::new("See"));
    window.settle();
    window
}

/// Those that are listed and not open.
fn others(window: &Window) -> Vec<ThreadId> {
    let app = &window.rt.state;
    overview::listed(app).iter().map(|it| it.id).filter(|it| Some(*it) != app.open).collect()
}

fn written(window: &Window) -> String {
    chips::source(window.rt.state.draft())
}

#[test]
fn a_thread_dragged_into_the_message_is_named_there() {
    let mut window = shown();
    let all = others(&window);
    let (one, two, three) = (all[0], all[1], all[2]);
    window.hold(&format!("/{one}"));
    window.drop_and("/composer-field", 0.5, |window| assert!(window.rt.state.list.naming));
    let app = &window.rt.state;
    assert_eq!(written(&window), format!("See {} ", app.thread_named(one)));
    assert!(!app.list.naming && app.list.dragged.is_none());

    // With one that is marked, all that are go there, but not the open one.
    window.rt.update(move |app, _| {
        *app.draft_mut() = TextEdit::new("");
        for id in [two, three, app.open.unwrap()] {
            app.press_thread(id, Mods { cmd: true, ..Mods::NONE });
        }
    });
    window.hold(&format!("/{three}"));
    window.drop_and("/composer-field", 0.5, |_| ());
    let app = &window.rt.state;
    let mut named = [two, three];
    named.sort_by_key(|it| all.iter().position(|id| id == it));
    let named = named.map(|it| app.thread_named(it) + " ").concat();
    assert_eq!(written(&window), named);
}

#[test]
fn the_palette_makes_way_for_a_thread_dragged_out_of_it() {
    let mut window = shown();
    window.rt.update(|app, tx| app.open_palette(None, tx));
    window.settle();
    // Looked for, as the threads are far below the commands.
    let id = others(&window)[0];
    let title = window.rt.state.state.threads[&id].title.clone();
    window.rt.key(KeyEvent::from(Key::Text(title)));
    window.settle();
    let line = window
        .rt
        .elements()
        .iter()
        .map(|it| it.path.clone())
        .find(|it| it.contains("palette") && it.ends_with(&format!("/{id}")));
    window.hold(&line.expect("the thread is offered"));
    window.settle();
    assert!(window.rt.state.palette.is_none() && window.rt.state.list.dragged.is_some());
    window.drop_and("/composer-field", 0.5, |_| ());
    assert_eq!(written(&window), format!("See {} ", window.rt.state.thread_named(id)));
    assert!(window.rt.state.list.dragged.is_none());
}

#[test]
fn a_thread_dragged_onto_another_folder_is_asked_to_move_there() {
    let mut window = shown();
    window.rt.state.list.grouping = Grouping::Project;
    window.settle();
    let app = &window.rt.state;
    let found = others(&window).into_iter().find_map(|id| {
        let folders = overview::groups(app);
        let folder = folders.iter().map(|it| it.id).find(|it| app.moves_to(id, *it).is_some())?;
        Some((id, folder))
    });
    let (id, folder) = found.expect("there is another project");
    let to = app.moves_to(id, folder).unwrap();
    window.hold(&format!("/{id}"));
    window.drop_and(&format!("/{folder}/heading"), 0.5, |window| {
        assert!(window.rt.elements().iter().any(|it| it.path.ends_with("/moves-here")));
    });
    assert!(window.rt.state.relocating.as_ref().is_some_and(|it| it.goes_to(id, to)));
}
