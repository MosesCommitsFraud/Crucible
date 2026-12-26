//! What the keys do in the sidebar: names, the hits of a search, and where the list goes.

use super::*;
use crate::link::News;
use crate::overview::Only;
use crate::said::{Hit, Seeker};
use crucible_proto::{Conversation, ItemKind, Said, SaidLine};

fn shown() -> Window {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor"));
    window.settle();
    window
}

fn renamed(window: &Window) -> Option<ThreadId> {
    window.rt.state.list.renaming.as_ref().map(|it| it.0)
}

/// One that is listed and not open.
fn other(window: &Window) -> ThreadId {
    let app = &window.rt.state;
    overview::listed(app).iter().map(|it| it.id).find(|it| Some(*it) != app.open).unwrap()
}

#[test]
fn a_thread_is_renamed_by_two_clicks_or_a_key_on_its_row() {
    let mut window = shown();
    let id = other(&window);
    let row = format!("/{id}");
    window.click(&row);
    window.click(&row);
    window.settle();
    assert_eq!(renamed(&window), Some(id));
    window.press(Key::Text("Anew".into()));
    window.press(Key::Enter);
    window.settle();
    assert_eq!(renamed(&window), None);

    // On the row that has the keyboard.
    let id = other(&window);
    window.rt.update(move |_, tx| tx.focus(id.to_string(), true));
    window.settle();
    window.press(Key::Function(2));
    window.settle();
    assert_eq!(renamed(&window), Some(id));
    window.press(Key::Escape);
    window.settle();

    // Pressing the open one leaves the keyboard elsewhere, and the key still means it.
    window.rt.update(move |app, _| app.open(id));
    window.settle();
    window.press(Key::Function(2));
    assert_eq!(renamed(&window), None, "nothing was pressed");
    window.click(&format!("/{id}"));
    window.settle();
    window.press(Key::Function(2));
    window.settle();
    assert_eq!(renamed(&window), Some(id));
}

#[test]
fn the_arrows_go_through_the_hits_from_the_field() {
    let mut window = shown();
    window.click("/tools/search/open");
    window.settle();
    window.press(Key::Text("e".into()));
    window.settle();
    let found: Vec<_> = overview::matching(&window.rt.state, "e").iter().map(|it| it.id).collect();
    assert!(found.len() > 2);
    let picked = |window: &Window| window.rt.state.picked_hit().map(|it| it.hit);
    assert_eq!(picked(&window), Some(Hit::Thread(found[0])));
    window.press(Key::Down);
    window.press(Key::Down);
    window.press(Key::Up);
    assert_eq!(picked(&window), Some(Hit::Thread(found[1])));
    window.press(Key::Up);
    window.press(Key::Up);
    window.settle();
    assert_eq!(picked(&window), Some(Hit::Thread(*found.last().unwrap())), "it goes round");
    assert!(window.rt.elements().iter().any(|it| it.path.ends_with("/picked")));
    window.press(Key::Enter);
    window.settle();
    assert_eq!(window.rt.state.open, found.last().copied());

    window.click("/search/text/sidebar-search");
    window.press(Key::Escape);
    window.settle();
    assert!(window.rt.state.list.search.text.is_empty());
    window.press(Key::Escape);
    window.settle();
    window.press(Key::Text("x".into()));
    window.settle();
    assert!(window.rt.state.list.search.text.is_empty(), "the field was left");
    let there = |end: &str| window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with(end));
    assert!(there("/tools/search/open") && !there("/search/text/sidebar-search"), "it is a sign again");
}

#[test]
fn what_was_found_in_a_message_is_found_in_its_thread() {
    let mut window = shown();
    let thread = window.rt.state.open.unwrap();
    let items = window.rt.state.chat.items().to_vec();
    let said = items.iter().find_map(|it| {
        let ItemKind::Text { text } = &it.kind else { return None };
        let word = text.split_whitespace().find(|it| it.chars().all(char::is_alphabetic))?;
        Some((it.id, word.to_owned()))
    });
    let (item, word) = said.unwrap();
    let away = other(&window);
    let typed = word.clone();
    window.rt.update(move |app, _| {
        app.open(away);
        app.list.search = TextEdit::new(&typed);
        let line = SaidLine { thread, item, text: format!("before {typed} after"), own: false };
        let said = Said { lines: vec![line], cut: false };
        app.hear(News::Said(typed, Seeker::List(Only::default()), Ok(said)));
    });
    window.settle();
    window.click(&format!("/said-{item}"));
    window.settle();
    // The conversation comes later.
    window.rt.update(move |app, _| {
        app.hear(News::Conversation(
            thread,
            Conversation { seq: 1, turns: Vec::new(), items, ..Conversation::default() },
        ));
    });
    window.settle();
    let app = &window.rt.state;
    assert_eq!((app.open, app.chat.finds()), (Some(thread), Some((word.as_str(), Some(item)))));
    // The keyboard is in the field that finds, although one was writing in that thread before.
    window.press(Key::Text("zz".into()));
    assert_eq!(window.rt.state.chat.finds(), Some(("zz", None)));
}

#[test]
fn another_filter_forgets_what_was_marked_and_begins_at_the_top() {
    let mut window = Window::sized((1440.0, 420.0), |app| *app = scene("harbor"));
    window.settle();
    let id = other(&window);
    window.rt.update(move |app, tx| {
        app.press_thread(id, Mods { shift: true, ..Mods::NONE });
        tx.scroll_to_y("column", 200.0);
    });
    window.settle();
    assert!(window.rt.state.list.marks.any());
    let project = window.rt.state.project().unwrap();
    window.rt.update(move |app, _| app.limit_to(vec![project]));
    window.settle();
    assert!(!window.rt.state.list.marks.any());
    let top = |end: &str| window.rect(end, |it| it.path.ends_with(end))[1];
    let list = top("/full/threads");
    let first = window.rt.elements().into_iter().filter(|it| it.path.contains("/full/threads/"));
    assert!(first.map(|it| it.rect[1]).fold(f32::INFINITY, f32::min) >= list);
}

#[test]
fn after_the_last_thread_the_first_one_is_next() {
    let mut app = scene("harbor");
    let listed: Vec<_> = overview::listed(&app)
        .iter()
        .filter(|it| overview::shelf(&app, it) == Shelf::Active)
        .map(|it| it.id)
        .collect();
    let last = *listed.last().unwrap();
    app.open(last);
    app.move_on(&[last]);
    assert_eq!(app.open, Some(listed[0]));
    app.move_on(&[listed[0]]);
    assert_eq!(app.open, Some(listed[1]));
}
