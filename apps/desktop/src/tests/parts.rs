//! The end of a long conversation is shown at once, and what was before it comes in above.

use crucible_proto::{Conversation, Item, ItemId};

use super::*;

const LOW: f32 = 500.0;

/// The rows in sight, and how far from the top of the window they are.
fn rows(window: &Window) -> Vec<(String, f32)> {
    let elements = window.rt.elements();
    let place = elements.iter().find(|it| !it.exiting && it.path.ends_with("/transcript")).unwrap().rect;
    let rows = elements.iter().filter(|it| !it.exiting).filter_map(|it| {
        let key = it.path.split_once("/transcript/rows/")?.1;
        let [_, y, _, high] = it.rect;
        (!key.contains('/') && y + high > place[1] && y < place[1] + place[3]).then(|| (key.to_owned(), y))
    });
    rows.collect()
}

/// A window with the end of a conversation, and what is before that.
fn window() -> (Window, ThreadId, Conversation) {
    let mut window = Window::sized((1100.0, LOW), |app| *app = scene("harbor"));
    let app = &mut window.rt.state;
    let thread = app.open.unwrap();
    let (mut turns, items) = (app.chat.turns().to_vec(), app.chat.items().to_vec());
    // The same was said three times before.
    let mut before = Conversation::default();
    for _ in 0..3 {
        for turn in &turns {
            let id = TurnId::new();
            let own = items.iter().filter(|it| it.turn == turn.id);
            before.items.extend(own.map(|it| Item { id: ItemId::new(), turn: id, ..it.clone() }));
            before.turns.push(Turn { id, ..turn.clone() });
        }
    }
    turns.splice(0..0, std::mem::take(&mut before.turns));
    // The end begins in the middle of a turn.
    let mut end = before.items.split_off(before.items.len() / 3 * 2 + 1);
    end.extend(items);
    let end = Conversation { turns, items: end, earlier: Some(9), ..Conversation::default() };
    app.chat.show(thread, end);
    assert_eq!(app.chat.wants_earlier(), Some((thread, 9)));
    window.settle();
    (window, thread, before)
}

fn come(window: &mut Window, thread: ThreadId, before: Conversation) {
    window.rt.update(move |app, tx| app.hear_in(News::Earlier(thread, 9, Ok(before)), tx));
}

fn is_same(before: &[(String, f32)], after: &[(String, f32)]) {
    assert!(!before.is_empty());
    for (key, y) in before {
        let now = after.iter().find(|it| it.0 == *key).unwrap_or_else(|| panic!("{key}: {after:?}"));
        assert!((now.1 - y).abs() < 1.0, "{before:?} {after:?}");
    }
}

#[test]
fn the_view_stays_where_it_is_while_older_parts_come_in_above() {
    // At the end, a little above it, and at the very top.
    for up in [0.0, 200.0, 90_000.0] {
        let (mut window, thread, before) = window();
        let [x, y, wide, high] = window.rect("chat", |it| it.path.ends_with("/transcript"));
        window.rt.wheel(x + wide / 2.0, y + high / 2.0, up);
        window.settle();
        let seen = rows(&window);
        let line = window.rect("what is still to come", |it| it.path.ends_with("/earlier"));
        assert_eq!(line[1] >= y, up > 1000.0, "{line:?}");
        let items = window.rt.state.chat.items().len();
        let more = before.items.len();
        come(&mut window, thread, before);
        // Not even for one frame.
        for _ in 0..3 {
            window.frame();
            is_same(&seen, &rows(&window));
        }
        window.settle();
        is_same(&seen, &rows(&window));
        assert_eq!(window.rt.state.chat.items().len(), items + more);
        assert!(!window.shows(texts().earlier_loading));
    }
}

#[test]
fn what_was_said_earlier_is_gone_to_once_it_is_there() {
    let (mut window, thread, before) = window();
    let first = before.items.iter().find(|it| matches!(it.kind, ItemKind::User { .. })).unwrap().id;
    window.rt.update(move |app, tx| {
        app.chat.seek(thread, first);
        app.chat.arrive(tx);
    });
    window.settle();
    let there = |window: &Window| rows(window).iter().any(|it| it.0 == first.to_string());
    assert!(!there(&window));
    come(&mut window, thread, before);
    window.settle();
    assert!(there(&window), "{:?}", rows(&window));
}

#[test]
fn a_part_that_does_not_come_says_so_and_is_asked_for_again() {
    let mut window = Window::sized((1280.0, 820.0), |app| *app = scene("earlier-coming"));
    let texts = texts();
    assert!(window.shows(texts.earlier_loading));
    let thread = window.rt.state.open.unwrap();
    window.rt.state.chat.wants_earlier();
    window.rt.update(move |app, _| app.hear(News::Earlier(thread, 9, Err(Reason::NoThread.into()))));
    window.settle();
    assert!(window.shows(texts.because_no_thread) && !window.shows(texts.earlier_loading));
    window.click("/earlier/again");
    window.settle();
    assert!(window.shows(texts.earlier_loading));
    assert_eq!(window.rt.state.chat.wants_earlier(), Some((thread, 9)));
}

fn ids(app: &App) -> Vec<ItemId> {
    app.chat.items().iter().map(|it| it.id).collect()
}

#[test]
fn a_long_thread_opens_with_its_end_and_goes_on_while_the_rest_comes() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        window.send("first");
        window.until(|app| app.chat.items().len() == 2 && !app.chat.working());
        let thread = window.rt.state.open.unwrap();
        let send = move |app: &App, text: String| {
            app.run(Command::Send { thread, text, attachments: Vec::new(), delivery: Delivery::Queue });
        };
        const STEPS: usize = 1500;
        send(&window.rt.state, ["tool long"; STEPS].join("\n"));
        window.until(|app| app.chat.items().len() == STEPS + 3 && !app.chat.working());
        let all = ids(&window.rt.state);

        window.new_thread();
        window.rt.update(move |app, _| app.open(thread));
        window.until(|app| !app.chat.items().is_empty());
        let app = &window.rt.state;
        assert!(!app.chat.is_whole() && ids(app).len() < all.len());
        assert_eq!(ids(app).last(), all.last());
        // It goes on, and the agent hears of it at once.
        send(app, "and now".into());
        window.until(|app| app.chat.is_whole() && app.chat.items().len() == STEPS + 5 && !app.chat.working());
        let app = &window.rt.state;
        assert_eq!(ids(app)[..STEPS + 3], all);
        let said = app.chat.answer();
        assert_eq!(said.as_deref(), Some("and now"));

        // What is asked for anew after something was missed takes nothing away meanwhile.
        let all = ids(app);
        window.rt.update(|app, _| app.refreshed(None));
        while window.rt.state.is_loading() {
            assert_eq!(ids(&window.rt.state), all);
            window.frame();
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(window.rt.state.chat.is_whole());
        assert_eq!(ids(&window.rt.state), all);
    });
}
