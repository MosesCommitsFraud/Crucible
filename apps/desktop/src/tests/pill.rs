//! What stands above the field: one thing at a time, and the rest once it is open.

use crucible_client::Update;
use crucible_proto::{Choice, Event, RequestKind, Turn, TurnState};

use super::{Window, scene, texts};
use crate::link::News;
use crate::reason::own;
use rune::{Key, TextEdit};

fn there(window: &Window, end: &str) -> bool {
    window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with(end))
}

#[test]
fn the_rest_is_listed_once_the_pill_is_open() {
    let mut window = Window::new(|app| {
        *app = scene("harbor-pill");
        app.pill_open = false;
    });
    window.settle();
    assert!(window.shows(texts().works) && !there(&window, "/lines/tasks"));
    window.click("/face/fold");
    window.settle();
    assert!(there(&window, "/lines/tasks") && there(&window, "/lines/background"));
    window.click("/face/fold");
    window.settle();
    assert!(!there(&window, "/lines/tasks"));
}

#[test]
fn a_press_anywhere_else_closes_it_and_still_does_what_it_is_for() {
    let mut window = Window::new(|app| *app = scene("harbor-pill"));
    window.settle();
    window.click("/lines/tasks");
    window.settle();
    assert!(there(&window, "/lines/tasks"), "a press inside changes nothing");
    window.click("/line/text/input");
    window.press(Key::Text("Go".into()));
    window.settle();
    assert!(!there(&window, "/lines/tasks") && window.rt.state.draft().text == "Go");
}

#[test]
fn an_error_is_said_once() {
    let said = |window: &Window, what: &str| {
        window.rt.elements().iter().filter(|it| !it.exiting && it.path.ends_with(what)).count()
    };
    // The failed turn says it itself.
    let mut window = Window::new(|app| *app = scene("harbor-failed"));
    window.settle();
    assert_eq!((said(&window, "/reason"), said(&window, "/problem")), (1, 0));
    // What the user did and did not work stands on the pill until it is put away, even while something is asked.
    for name in ["harbor-failed", "harbor-approval"] {
        let mut window = Window::new(|app| {
            *app = scene(name);
            app.problem = Some(own(&"The folder is gone."));
        });
        window.settle();
        assert!(window.shows("The folder is gone.") && there(&window, "/problem"));
        assert!(!there(&window, "/problem-place"));
        window.click("/problem/acts/dismiss");
        window.settle();
        assert!(!window.shows("The folder is gone."));
    }
}

#[test]
fn what_goes_on_is_one_small_line_until_it_is_opened() {
    let mut window = Window::new(|app| *app = scene("harbor-working"));
    window.settle();
    assert!(there(&window, "/head/line") && !there(&window, "/list/parts"));
    window.click("/head/line");
    window.settle();
    assert!(there(&window, "/list/parts"));
}

#[test]
fn what_is_asked_opens_by_itself_and_gets_room() {
    let mut window = Window::new(|app| *app = scene("harbor-approval"));
    window.settle();
    let rect = |window: &Window, end: &str| window.rect(end, |it| !it.exiting && it.path.ends_with(end));
    let room = |window: &Window| rect(window, "/pill-room")[3];
    // Nothing that is said lies behind it.
    assert!((room(&window) - rect(&window, "/pill-stack")[3] - 8.0).abs() < 1.0);
    let open = room(&window);
    window.click("/foot/head");
    window.settle();
    assert!(!there(&window, "/yes") && window.shows(texts().command_approval));
    assert!(room(&window) < open);
    window.click("/foot/head");
    window.settle();
    assert!(there(&window, "/yes"));
}

#[test]
fn the_pill_goes_while_the_field_offers_something() {
    let mut window = Window::new(|app| *app = scene("harbor-working"));
    window.settle();
    assert!(there(&window, "/pill"));
    window.click("/line/text/input");
    window.press(Key::Text("/".into()));
    window.settle();
    assert!(!there(&window, "/pill"));
    // What it needs stays free, so that the field does not jump.
    assert!(there(&window, "/pill-room"));
}

#[test]
fn the_field_has_one_line_until_the_text_needs_more() {
    let mut window = Window::new(|app| *app = scene("harbor"));
    let high = |window: &Window| window.rect("the field", |it| it.path.ends_with("/composer-field"))[3];
    window.rt.update(|app, _| *app.draft_mut() = TextEdit::new("Open it"));
    window.settle();
    assert!(high(&window) <= 50.0 && !there(&window, "/write/foot"));
    // The keyboard stays in the field while it changes its shape.
    window.click("/line/text/input");
    window.press(Key::Text(" and say which of the tests you ran, how long each of them took and why".into()));
    window.press(Key::Text(", then wait for me".into()));
    window.settle();
    assert!(high(&window) > 80.0 && there(&window, "/write/foot"));
    window.press(Key::Text("!".into()));
    window.settle();
    assert!(window.rt.state.draft().text.ends_with("wait for me!"));
}

#[test]
fn a_turn_says_what_it_changed_for_a_while() {
    let mut window = Window::new(|app| *app = scene("harbor-working"));
    window.settle();
    let app = &window.rt.state;
    let open = app.open.unwrap();
    let turn = app.state.active_turn(open).unwrap().clone();
    let files = app.chat.changed_in(turn.id).files.len();
    let says = (texts().files_along)(files);
    assert!(files > 0 && !there(&window, "/done"));
    window.rt.update(move |app, tx| {
        let ended = Some(app.now);
        let turn = Turn { state: TurnState::Finished, ended, ..turn.clone() };
        app.hear_in(News::from(Update::Event { seq: u64::MAX, event: Event::Turn(turn) }), tx);
    });
    window.settle();
    assert!(there(&window, "/done") && window.shows(&says));
    window.rt.update(|app, tx| {
        let later = app.now + 13_000;
        app.keep_done(later, tx);
    });
    window.settle();
    assert!(!there(&window, "/done"));

    // One that was over before its thread was opened says nothing.
    let mut window = Window::new(|app| *app = scene("harbor-working"));
    window.settle();
    window.rt.update(|app, tx| {
        let turn = app.state.active_turn(app.open.unwrap()).unwrap().clone();
        let (thread, turn) = (turn.thread, Turn { state: TurnState::Finished, ..turn });
        app.new_thread(None);
        app.keep_done(app.now, tx);
        app.open(thread);
        app.hear_in(News::from(Update::Event { seq: u64::MAX, event: Event::Turn(turn) }), tx);
    });
    window.settle();
    assert!(!there(&window, "/done"));
}

#[test]
fn the_way_to_the_end_is_a_part_of_the_pill() {
    let mut window = Window::sized((780.0, 480.0), |app| *app = scene("harbor-turn-done"));
    window.settle();
    assert!(!there(&window, "/to-end"));
    let room = |window: &Window| window.rect("room", |it| it.path.ends_with("/pill-room"))[3];
    let before = room(&window);
    window.rt.wheel(400.0, 150.0, 5000.0);
    window.settle();
    assert!(window.rt.state.chat.is_far());
    assert!(there(&window, "/foot/to-end-place/to-end"));
    assert_eq!(room(&window), before);
    window.click("/to-end");
    window.settle();
    assert!(!window.rt.state.chat.is_far() && !there(&window, "/to-end"));

    // With nothing else to say the pill says it, and nothing moves for it.
    let mut window = Window::sized((780.0, 480.0), |app| *app = scene("harbor"));
    window.settle();
    window.rt.wheel(400.0, 150.0, 5000.0);
    window.settle();
    assert!(window.rt.state.chat.is_far() && window.shows(texts().scroll_to_end));
    assert!(room(&window) < 1.0);
}

#[test]
fn a_few_short_answers_stand_beside_each_other() {
    let mut window = Window::new(|app| {
        *app = scene("harbor-question");
        let request = app.state.requests.values_mut().find(|it| Some(it.thread) == app.open).unwrap();
        let RequestKind::Question { questions } = &mut request.kind else { panic!("it is a question") };
        questions.truncate(1);
        questions[0].text = "Shall I go on?".into();
        let choice = |it: &str| Choice { label: it.into(), description: String::new() };
        questions[0].options = ["Yes", "No", "Later"].map(choice).to_vec();
    });
    window.settle();
    let at = |window: &Window, it: &str| window.rect(it, |el| el.path.ends_with(&format!("/options/{it}")));
    let [yes, no, later] = ["Yes", "No", "Later"].map(|it| at(&window, it));
    assert!(yes[1] == no[1] && no[1] == later[1] && yes[0] < no[0] && no[0] < later[0]);
    assert!((yes[2] - no[2]).abs() < 0.6 && (no[2] - later[2]).abs() < 0.6 && yes[3] >= 27.0);
    let wide = window.rect("the pill", |it| it.path.ends_with("/pill-line/pill"))[2];
    assert!((wide - 308.0).abs() < 1.0, "{wide}");
    window.click("/options/No");
    window.settle();
    let app = &window.rt.state;
    assert_eq!(app.answers(), [["No"]]);
}

#[test]
fn what_is_too_long_is_said_until_it_is_shorter() {
    let mut window = Window::new(|app| *app = scene("harbor"));
    window.settle();
    window.rt.update(|app, _| *app.draft_mut() = TextEdit::new("a ".repeat(60_010)));
    window.settle();
    assert!(there(&window, "/too-long") && !window.rt.state.can_send());
    window.rt.update(|app, _| *app.draft_mut() = TextEdit::new("a ".repeat(100)));
    window.settle();
    assert!(!there(&window, "/too-long") && window.rt.state.can_send());
}

#[test]
fn a_turn_that_is_stopped_cannot_be_stopped_again() {
    let mut window = Window::new(|app| *app = scene("harbor-working"));
    window.settle();
    assert!(window.names(texts().stop));
    window.rt.update(|app, tx| {
        let turn = app.state.active_turn(app.open.unwrap()).unwrap().clone();
        let turn = Turn { state: TurnState::Stopping, ..turn };
        app.hear_in(News::from(Update::Event { seq: u64::MAX, event: Event::Turn(turn) }), tx);
    });
    window.settle();
    let stop = window.rt.elements().into_iter().find(|it| it.path.ends_with("/controls/stop")).unwrap();
    assert_eq!(stop.label.as_deref(), Some(texts().stopping));
}

#[test]
fn an_open_pill_shows_the_command_the_files_and_who_helps() {
    let mut window = Window::new(|app| *app = scene("harbor-pill-agents"));
    window.settle();
    let app = &window.rt.state;
    let command = app.chat.running_command().unwrap().lines().next().unwrap().to_owned();
    assert!(window.shows(&command) && there(&window, "/lines/tasks"));
    let of = |window: &Window, start: &str| {
        let parts = |it: &str| it.rsplit('/').next().is_some_and(|it| it.starts_with(start));
        window.rt.elements().iter().filter(|it| !it.exiting && it.role == "button" && parts(&it.path)).count()
    };
    // With more than four of them the last line leads to all.
    assert_eq!((of(&window, "agent-"), of(&window, "all-agents")), (3, 1));
    window.click("/all-agents");
    window.settle();
    assert_eq!(window.rt.state.panel.shown, crate::tabs::Tab::Subagents);
}

#[test]
fn what_is_put_aside_lights_its_sign_once() {
    let mut window = Window::new(|app| *app = scene("harbor"));
    window.settle();
    window.rt.update(|app, tx| app.write(tx));
    window.press(Key::Text("later".into()));
    window.command('s');
    window.frame();
    assert!(there(&window, "/foot/stash") && window.rt.state.stash.lit.is_some());
    // The sign is enough, and its name is for who cannot see it.
    assert!(!window.shows(texts().stash) && window.names(texts().stash));
    window.rt.update(|app, tx| {
        let later = app.now + 60_000;
        assert!(app.keep_stash(later, tx) && app.stash.lit.is_none());
    });
}

#[test]
fn the_marked_command_shows_all_it_says() {
    let mut window = Window::sized((780.0, 480.0), |app| *app = scene("harbor-skills"));
    window.settle();
    let lines = |window: &Window| {
        let all = window.rt.elements().into_iter().filter(|it| !it.exiting && it.role == "option");
        all.map(|it| it.rect[3]).collect::<Vec<_>>()
    };
    let cut = |high: &f32| (*high - 32.0).abs() < 0.5;
    let first = lines(&window);
    assert!(first.iter().filter(|it| !cut(it)).count() <= 1, "{first:?}");
    let mut opened = first.iter().any(|it| *it > 40.0);
    for _ in 0..first.len() {
        window.press(Key::Down);
        window.settle();
        opened |= lines(&window).iter().any(|it| *it > 40.0);
    }
    assert!(opened, "none of them has more to say than fits");
}

#[test]
fn a_chip_is_as_wide_with_its_cross_as_without() {
    let mut window = Window::new(|app| *app = scene("harbor-pasted-file"));
    window.settle();
    let chip = |window: &Window| window.rect("chip", |it| it.path.ends_with("/chips/row/0"));
    let seen = |window: &Window| {
        let elements = window.rt.elements();
        elements
            .iter()
            .find(|it| it.path.ends_with("/chips/row/0/end/solid/remove"))
            .is_some_and(|it| it.opacity > 0.9)
    };
    let [x, y, width, high] = chip(&window);
    assert!(!seen(&window));
    window.rt.pointer_move(x + width / 2.0, y + high / 2.0);
    window.settle();
    assert!(seen(&window));
    assert_eq!(chip(&window), [x, y, width, high]);

    // That a text became a file is said as long as the file goes along.
    let says = texts().long_paste.replacen("{}", "pasted-text.txt", 1);
    assert!(window.shows(&says));
    window.click("/chips/row/0/end/solid/remove");
    window.settle();
    assert!(!window.shows(&says));
}

#[test]
fn it_grows_and_shrinks_in_its_place() {
    let mut window = Window::new(|app| *app = scene("harbor-approval"));
    window.settle();
    let rect = |window: &Window| window.rect("pill", |it| it.path.ends_with("/pill-line/pill"));
    let [x, y, width, high] = rect(&window);
    let (middle, below) = (x + width / 2.0, y + high);
    let mut before = high;
    // Folded and opened again. All the time its foot stays where it is, and no frame skips ahead.
    for grows in [false, true] {
        window.click("/foot/head");
        let mut moved = 0;
        for _ in 0..40 {
            let [x, y, width, high] = rect(&window);
            assert!((x + width / 2.0 - middle).abs() < 1.0 && (y + high - below).abs() < 1.0);
            assert!(if grows { high >= before - 0.5 } else { high <= before + 0.5 }, "{before} {high}");
            assert!((high - before).abs() < 40.0, "{before} {high}");
            moved += usize::from((high - before).abs() > 0.5);
            before = high;
            window.frame();
        }
        assert!(moved > 5, "it was there at once");
    }
}

#[test]
fn how_long_it_works_stands_beside_what_it_does() {
    let mut window = Window::new(|app| {
        *app = scene("harbor-working");
        app.pill_open = false;
    });
    // The pill is just as wide as its words, and at some sizes rounding makes them a little wider.
    for step in 0..=50_u8 {
        let scale = 1.0 + f32::from(step) * 0.025;
        window.rt.set_system_text_scale(scale);
        window.settle();
        let high = window.rect("the face", |it| !it.exiting && it.path.ends_with("/face/working"))[3];
        assert!(high <= crate::pill::HIGH + 0.5, "{high} at {scale}");
    }
}

#[test]
fn a_closed_pill_of_several_lines_covers_nothing() {
    let mut window = Window::sized((780.0, 600.0), |app| {
        *app = scene("harbor-background");
        app.pill_open = false;
    });
    let high = |window: &Window, end: &str| window.rect(end, |it| !it.exiting && it.path.ends_with(end))[3];
    let name = |window: &mut Window, title: String| {
        window.rt.update(move |app, _| {
            let open = app.open.unwrap();
            app.state.threads.get_mut(&open).unwrap().background[0].title = title.clone();
        });
        window.settle();
    };
    name(&mut window, "cargo test ".repeat(30));
    let pill = high(&window, "/pill-line/pill");
    assert!(pill > crate::pill::HIGH * 1.5, "it has one line only");
    assert!((high(&window, "/pill-room") - pill - 8.0).abs() < 1.0);
    // With less to say it gives the room back.
    name(&mut window, "ls".into());
    let pill = high(&window, "/pill-line/pill");
    assert!(pill <= crate::pill::HIGH + 2.5, "{pill}");
    assert!((high(&window, "/pill-room") - pill - 8.0).abs() < 1.0);
}

#[test]
fn the_room_of_a_question_goes_with_it() {
    for name in ["harbor-question", "harbor-approval"] {
        let mut window = Window::sized((1100.0, 700.0), |app| *app = scene(name));
        window.settle();
        let high =
            |window: &Window, end: &str| window.rect(end, |it| !it.exiting && it.path.ends_with(end))[3];
        assert!(high(&window, "/pill-room") > 100.0);
        // It is answered and the conversation goes on, so that the window is drawn twice before its next frame.
        window.rt.update(|app, _| {
            let thread = app.open.unwrap();
            app.state.requests.clear();
            app.state.threads.get_mut(&thread).unwrap().background.clear();
            let (mut turns, mut items) = (app.chat.turns().to_vec(), app.chat.items().to_vec());
            turns.iter_mut().for_each(|it| it.state = TurnState::Finished);
            for _ in 0..6 {
                let more = app.chat.items().to_vec();
                items.extend(
                    more.into_iter()
                        .map(|it| crucible_proto::Item { id: crucible_proto::ItemId::new(), ..it }),
                );
            }
            app.chat.show(
                thread,
                crucible_proto::Conversation {
                    seq: 1,
                    turns,
                    items,
                    ..crucible_proto::Conversation::default()
                },
            );
        });
        window.settle();
        let room = high(&window, "/pill-room");
        assert!(room <= crate::pill::HIGH + 8.0, "{name} keeps {room}");
    }
}

#[test]
fn all_lines_of_an_open_pill_begin_at_one_edge() {
    for (wide, scale) in [(1440.0, 1.0), (720.0, 1.0), (900.0, 1.5)] {
        let mut window = Window::sized((wide, 700.0), |app| *app = scene("harbor-pill-commands"));
        window.rt.set_system_text_scale(scale);
        window.settle();
        let rect = |end: &str| window.rect(end, |it| !it.exiting && it.path.ends_with(end));
        let pill = rect("/pill-line/pill");
        let foot = rect("/background/what/sign");
        let acts = rect("/background/acts");
        for line in ["b1", "b3"] {
            let name = rect(&format!("/task-{line}/name"));
            let took = rect(&format!("/task-{line}/took"));
            let said = rect("/background/what/said");
            assert!((name[0] - said[0]).abs() < 1.0, "{name:?} {said:?} at {wide}");
            assert!(name[0] + name[2] <= took[0], "they lie on each other");
            assert!(took[0] + took[2] <= pill[0] + pill[2] - 10.0, "it sticks out");
        }
        assert!((foot[0] - pill[0] - 14.0).abs() < 1.5, "{foot:?} {pill:?}");
        assert!(acts[0] + acts[2] <= pill[0] + pill[2]);
    }
}
