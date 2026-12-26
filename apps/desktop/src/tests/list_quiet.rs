//! What the list of threads does before and around a press.

use super::*;
use crate::app::Notice;
use crate::link::News;
use crucible_client::Update;
use crucible_proto::{Conversation, Event};

fn shown() -> Window {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor"));
    window.settle();
    window
}

/// Those that can be pressed and settled, from above.
fn resting(window: &Window) -> Vec<ThreadId> {
    let app = &window.rt.state;
    let rests = |it: &&Thread| {
        let shelf = overview::shelf(app, it);
        app.open != Some(it.id)
            && !it.pinned
            && shelf == Shelf::Active
            && app.state.active_turn(it.id).is_none()
    };
    overview::listed(app).into_iter().filter(rests).map(|it| it.id).collect()
}

fn point_at(window: &mut Window, id: ThreadId) {
    let row = format!("/{id}");
    let [x, y, wide, high] = window.rect(&row, |it| it.path.ends_with(&row));
    window.rt.pointer_move(x + wide / 2.0, y + high / 2.0);
    window.settle();
}

#[test]
fn a_thread_below_the_pointer_is_there_with_the_click() {
    let mut window = shown();
    let id = resting(&window)[0];
    let items = window.rt.state.chat.items().to_vec();
    let (last, first) = items.split_last().unwrap();
    let (last, first) = (last.clone(), first.to_vec());
    let come = move |app: &mut App| {
        app.hear(News::Conversation(
            id,
            Conversation { seq: 1, turns: Vec::new(), items: first.clone(), ..Conversation::default() },
        ));
    };

    point_at(&mut window, id);
    let said = come.clone();
    window.rt.update(move |app, _| {
        said(app);
        // What happens until the click is not missed.
        app.happened(2, Event::Item(crucible_proto::Item { thread: id, ..last }));
    });
    window.click(&format!("/{id}"));
    let app = &window.rt.state;
    assert_eq!((app.open, app.chat.thread(), app.is_loading()), (Some(id), Some(id), false));
    assert_eq!(app.chat.items().len(), items.len());

    // A while after the pointer left it is not kept.
    let id = resting(&window)[0];
    point_at(&mut window, id);
    window.rt.pointer_move(900.0, 400.0);
    window.settle();
    window.rt.state.clock = || (scene("harbor").clock)() + 1_500;
    window.settle();
    window.rt.update(move |app, _| come(app));
    window.click(&format!("/{id}"));
    assert!(window.rt.state.is_loading());
}

#[test]
fn a_row_that_just_moved_cannot_be_pressed() {
    let mut window = shown();
    let rows = resting(&window);
    let (first, second, third) = (rows[0], rows[1], rows[2]);
    let open = window.rt.state.open;
    window.rt.update(move |app, _| app.happened(1, Event::ThreadRemoved(first)));
    window.frame();
    window.click(&format!("/{second}"));
    assert_eq!(window.rt.state.open, open, "it was somewhere else");
    window.rt.state.clock = || (scene("harbor").clock)() + 600;
    window.settle();
    window.click(&format!("/{second}"));
    assert_eq!(window.rt.state.open, Some(second));

    // What the user did themself moves nothing away from them.
    window.rt.update(move |app, _| {
        app.note_act();
        app.happened(2, Event::ThreadRemoved(second));
    });
    window.frame();
    window.click(&format!("/{third}"));
    assert_eq!(window.rt.state.open, Some(third));
}

#[test]
fn rows_move_when_a_thread_is_back_that_was_put_off() {
    let mut window = shown();
    let (first, second) = (resting(&window)[0], resting(&window)[1]);
    let guards = |window: &Window| {
        let all = window.rt.elements();
        all.iter().filter(|it| !it.exiting && it.path.ends_with("/moved")).count()
    };
    window.rt.update(move |app, _| {
        app.note_act();
        let until = Some((app.clock)() + 30_000);
        app.happened(1, Event::Thread(Thread { snoozed_until: until, ..app.state.threads[&first].clone() }));
    });
    window.settle();
    assert_eq!((resting(&window)[0], guards(&window)), (second, 0));
    window.rt.state.clock = || (scene("harbor").clock)() + 61_000;
    window.settle();
    assert_eq!(resting(&window)[0], first);
    assert!(guards(&window) > 0);
}

#[test]
fn the_palette_shows_what_was_put_off_only_while_there_is_any() {
    let mut window = shown();
    let first = resting(&window)[0];
    let has = |window: &Window, end: &str| {
        window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with(end))
    };
    let off = window.rt.state.state.threads.values().filter(|it| it.snoozed_until.is_some());
    let off: Vec<_> = off.cloned().collect();
    window.rt.update(|app, _| {
        for it in off {
            app.happened(1, Event::Thread(Thread { snoozed_until: None, ..it }));
        }
    });
    window.rt.update(|app, tx| app.toggle_palette(tx));
    window.settle();
    window.press(Key::Text(texts().show_snoozed.to_lowercase()));
    window.settle();
    assert!(!window.shows(texts().show_snoozed));
    window.rt.update(move |app, _| {
        app.happened(
            1,
            Event::Thread(Thread { snoozed_until: Some(Time::MAX), ..app.state.threads[&first].clone() }),
        );
    });
    window.settle();
    window.press(Key::Enter);
    window.settle();
    assert!(window.rt.state.palette.is_none() && window.rt.state.list.snoozed);
    assert!(has(&window, &format!("/{first}")));
}

#[test]
fn the_rows_slide_when_another_thread_leaves() {
    let mut window = shown();
    let rows = resting(&window);
    let (gone, next) = (rows[0], format!("/{}", rows[1]));
    let top = |window: &Window| window.rect(&next, |it| it.path.ends_with(&next))[1];
    let before = top(&window);
    window.rt.update(move |app, tx| {
        app.hear_in(Update::Event { seq: 1, event: Event::ThreadRemoved(gone) }.into(), tx);
    });
    for _ in 0..3 {
        window.frame();
    }
    let during = top(&window);
    let row = format!("/{gone}");
    let leaves = window.rt.elements().iter().any(|it| it.exiting && it.path.ends_with(&row));
    window.settle();
    let after = top(&window);
    assert!(after < during && during < before, "{after} {during} {before}");
    assert!(leaves, "it fades");
}

#[test]
fn several_are_settled_by_dragging_over_their_buttons() {
    let mut window = shown();
    let rows = resting(&window);
    let (first, last) = (rows[0], rows[2]);
    let between = {
        let listed = window.rt.state.listed_rows();
        let place = |id| listed.iter().position(|it| *it == id).unwrap();
        let all = listed[place(first)..=place(last)].iter().copied();
        all.filter(|it| rows.contains(it)).collect::<Vec<_>>()
    };
    let button = |window: &Window| {
        let found =
            |it: &&ElementInfo| it.path.contains(&format!("/{first}/")) && it.path.ends_with("/aside");
        window.rt.elements().iter().find(found).unwrap().path.clone()
    };
    let badges = |window: &Window| {
        let all = window.rt.elements();
        all.iter().filter(|it| !it.exiting && it.path.ends_with("/swept")).count()
    };

    // Outside of the list it does nothing.
    point_at(&mut window, first);
    let from = button(&window);
    window.hold(&from);
    assert_eq!(badges(&window), 1);
    window.drop_and("/composer", 0.5, |window| assert_eq!(badges(window), 0));
    assert!(window.rt.state.list.notice.is_none() && badges(&window) == 0);

    point_at(&mut window, first);
    let from = button(&window);
    window.hold(&from);
    window.drop_and(&format!("/{last}"), 0.5, |window| assert_eq!(badges(window), between.len()));
    let notice = window.rt.state.list.notice.as_ref();
    assert!(matches!(notice, Some(Notice::Settled(threads, None)) if *threads == between));
    assert_eq!(badges(&window), 0);
}
