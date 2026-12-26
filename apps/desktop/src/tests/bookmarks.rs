//! Going back to a thread leads to where the user was in it.

use std::collections::HashMap;

use crucible_proto::{Conversation, Item, ItemId, ItemKind, ThreadId, Turn, TurnId};

use super::{Window, scene};
use crate::link::News;

const HIGH: f32 = 500.0;

/// The open thread, another one, and a window that is too low for the conversation.
fn window() -> (Window, ThreadId, ThreadId) {
    let mut window = Window::sized((1100.0, HIGH), |app| *app = scene("harbor"));
    window.settle();
    let here = window.rt.state.open.unwrap();
    let other = *window.rt.state.state.threads.keys().find(|it| **it != here).unwrap();
    (window, here, other)
}

/// Opens it, with what the daemon says about it.
fn open(window: &mut Window, thread: ThreadId, conversation: Conversation) {
    window.rt.update(move |app, _| app.open(thread));
    window.settle();
    window.rt.update(move |app, tx| app.hear_in(News::Conversation(thread, conversation), tx));
    window.settle();
}

fn conversation(window: &Window) -> Conversation {
    let chat = &window.rt.state.chat;
    Conversation {
        seq: 1,
        turns: chat.turns().to_vec(),
        items: chat.items().to_vec(),
        ..Conversation::default()
    }
}

/// The rows of the conversation that are in sight, and how far from the top of it they are.
fn rows(window: &Window) -> Vec<(String, f32)> {
    let elements = window.rt.elements();
    let at = |it: &str| elements.iter().find(|el| !el.exiting && el.path.ends_with(it)).unwrap().rect;
    let [_, top, _, high] = at("/transcript");
    let inside = elements.iter().filter(|it| !it.exiting);
    let rows = inside.filter_map(|it| {
        let key = it.path.split_once("/transcript/rows/")?.1;
        let [_, y, _, tall] = it.rect;
        (!key.contains('/') && y + tall > top && y < top + high).then(|| (key.to_owned(), y - top))
    });
    rows.collect()
}

#[test]
fn a_thread_opens_again_where_the_user_was() {
    let (mut window, here, other) = window();
    let said = conversation(&window);
    let end = rows(&window);
    let [x, y, wide, high] = window.rect("chat", |it| it.path.ends_with("/transcript"));
    window.rt.wheel(x + wide / 2.0, y + high / 2.0, 420.0);
    window.settle();
    let before = rows(&window);
    assert_ne!(before, end);

    let empty = Conversation { seq: 1, ..Conversation::default() };
    open(&mut window, other, empty.clone());
    open(&mut window, here, said.clone());
    let after = rows(&window);
    assert_eq!(after[0].0, before[0].0);
    assert!((after[0].1 - before[0].1).abs() < 1.0, "{after:?} {before:?}");

    // Whoever was at the end comes back to the end.
    window.rt.wheel(x + wide / 2.0, y + high / 2.0, -9000.0);
    window.settle();
    open(&mut window, other, empty);
    open(&mut window, here, said);
    assert_eq!(rows(&window), end);
}

#[test]
fn a_thread_opens_at_the_last_message_of_the_user_where_that_is_wanted() {
    let (mut window, here, other) = window();
    let mut said = conversation(&window);
    // The same was said before.
    let (turns, items) = (said.turns.clone(), said.items.clone());
    let before: HashMap<_, _> = turns.iter().map(|it| (it.id, TurnId::new())).collect();
    let turns = turns.into_iter().map(|it| Turn { id: before[&it.id], ..it });
    let items = items.into_iter().map(|it| Item { id: ItemId::new(), turn: before[&it.turn], ..it });
    said.turns.splice(0..0, turns.collect::<Vec<_>>());
    said.items.splice(0..0, items.collect::<Vec<_>>());
    let end = rows(&window);
    let mine = last_said(&window);
    let empty = Conversation { seq: 1, ..Conversation::default() };
    window.rt.state.settings.opens_at_mine = true;
    open(&mut window, other, empty);
    open(&mut window, here, said);
    let after = rows(&window);
    assert_ne!(after, end);
    let message = after.iter().find(|it| it.0 == mine).expect("it is in sight");
    assert!((message.1 - 16.0).abs() < 1.0, "{after:?}");
}

fn last_said(window: &Window) -> String {
    let items = window.rt.state.chat.items();
    items.iter().rfind(|it| matches!(it.kind, ItemKind::User { .. })).unwrap().id.to_string()
}
