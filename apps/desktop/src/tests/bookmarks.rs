//! Going back to a thread leads to where the user was in it.

use std::collections::HashMap;

use super::*;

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

/// The same said several times over, so that far more than a window full is there.
fn long(window: &Window) -> Conversation {
    let mut said = conversation(window);
    let (turns, items) = (said.turns.clone(), said.items.clone());
    for _ in 0..12 {
        let ids: HashMap<_, _> = turns.iter().map(|it| (it.id, TurnId::new())).collect();
        let turns = turns.iter().map(|it| Turn { id: ids[&it.id], ..it.clone() });
        let items = items.iter().map(|it| Item { id: ItemId::new(), turn: ids[&it.turn], ..it.clone() });
        said.turns.splice(0..0, turns.collect::<Vec<_>>());
        said.items.splice(0..0, items.collect::<Vec<_>>());
    }
    said
}

/// Presses the row of a thread in the list, whose conversation was fetched while the pointer rested there.
fn press(window: &mut Window, thread: ThreadId, conversation: Conversation) {
    window.rt.update(move |app, tx| {
        app.rest_on(thread, true, tx);
        app.hear_in(News::Conversation(thread, conversation), tx);
    });
    window.settle();
    window.click(&format!("/{thread}"));
}

fn scroll(window: &mut Window, up: f32) {
    let [x, y, wide, high] = window.rect("chat", |it| it.path.ends_with("/transcript"));
    window.rt.wheel(x + wide / 2.0, y + high / 2.0, up);
    window.settle();
}

#[test]
fn a_thread_that_is_pressed_is_where_it_was_left_from_the_first_frame_on() {
    // Where the one was left, and where the other one was.
    for (up, up_there) in [(0.0, 0.0), (3000.0, 0.0), (0.0, 3000.0), (3000.0, 5000.0)] {
        let (mut window, here, other) = window();
        let (said, there) = (long(&window), long(&window));
        open(&mut window, other, there.clone());
        open(&mut window, here, said.clone());
        scroll(&mut window, up);
        let left = rows(&window);
        // More than once, as each time is to be noted anew.
        for round in 0..3 {
            press(&mut window, other, there.clone());
            window.settle();
            if round == 0 {
                scroll(&mut window, up_there);
            }
            press(&mut window, here, said.clone());
            for frame in 0..40 {
                window.frame();
                is_at(&window, &left, &format!("{up} {up_there}, round {round}, frame {frame}"));
            }
            assert_eq!(window.rt.state.chat.is_far(), up > 0.0);
        }
    }
}

#[track_caller]
fn is_at(window: &Window, left: &[(String, f32)], when: &str) {
    let now = rows(window);
    assert_eq!(now[0].0, left[0].0, "{when}");
    assert!((now[0].1 - left[0].1).abs() < 1.0, "{when}: {now:?} {left:?}");
}

#[test]
fn a_long_thread_opens_where_it_was_left_though_that_part_comes_later() {
    for up in [420.0, 3000.0] {
        let (mut window, here, other) = window();
        let (said, items) = (long(&window), conversation(&window).items.len());
        let empty = Conversation { seq: 1, ..Conversation::default() };
        open(&mut window, other, empty.clone());
        open(&mut window, here, said.clone());
        scroll(&mut window, up);
        let left = rows(&window);
        open(&mut window, other, empty);

        let mut end = said;
        let tail = end.items.split_off(end.items.len() - items);
        let before = std::mem::replace(&mut end.items, tail);
        end.earlier = Some(9);
        press(&mut window, here, end);
        for _ in 0..5 {
            window.frame();
        }
        window.rt.state.chat.wants_earlier();
        let before = Conversation { seq: 1, items: before, ..Conversation::default() };
        window.rt.update(move |app, tx| app.hear_in(News::Earlier(here, 9, Ok(before)), tx));
        for frame in 0..40 {
            window.frame();
            is_at(&window, &left, &format!("{up}, frame {frame}"));
        }
    }
}

#[test]
fn a_thread_whose_place_does_not_come_can_be_scrolled() {
    let (mut window, here, other) = window();
    let said = long(&window);
    let empty = Conversation { seq: 1, ..Conversation::default() };
    open(&mut window, other, empty.clone());
    open(&mut window, here, said.clone());
    scroll(&mut window, 90_000.0);
    open(&mut window, other, empty);
    let mut end = said;
    end.items.drain(..end.items.len() / 2);
    end.earlier = Some(9);
    press(&mut window, here, end);
    window.rt.state.chat.wants_earlier();
    let failed = News::Earlier(here, 9, Err(Reason::NoThread.into()));
    window.rt.update(move |app, tx| app.hear_in(failed, tx));
    window.settle();
    let end = rows(&window);
    // Little by little, as a hand does it.
    for _ in 0..5 {
        scroll(&mut window, 10.0);
    }
    assert_ne!(rows(&window), end);
}

#[test]
fn a_thread_that_opens_at_its_end_goes_on_following_it() {
    let (mut window, here, other) = window();
    let (said, there) = (long(&window), long(&window));
    open(&mut window, here, said.clone());
    open(&mut window, other, there);
    scroll(&mut window, 3000.0);
    press(&mut window, here, said.clone());
    window.settle();
    let mut last = said.items.last().unwrap().clone();
    (last.id, last.kind) = (ItemId::new(), ItemKind::Text { text: "And more.\n\n".repeat(40) });
    let key = last.id.to_string();
    window.rt.update(move |app, tx| {
        app.hear_in(News::from(Update::Event { seq: 2, event: Event::Item(last) }), tx)
    });
    window.settle();
    assert!(!window.rt.state.chat.is_far());
    assert!(rows(&window).iter().any(|it| it.0 == key));
}
