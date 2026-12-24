//! What the conversation itself offers: names that lead to files, tables to copy, and marks to go by.

use crucible_proto::ItemKind;
use rune::Key;

use super::{Window, scene, texts};

#[test]
fn a_file_the_user_names_leads_there() {
    let mut window = Window::new(|app| *app = scene("harbor-sent"));
    window.settle();
    assert!(window.shows("checkout.test.ts") && !window.shows("@tests/checkout.test.ts"));
    // A file that was sent along leads there as well.
    window.click_text("checkout-plan.pdf");
    window.settle();
    let app = &window.rt.state;
    assert!(app.beside() && app.panel.shown.is_files());
}

#[test]
fn a_steering_message_says_whether_the_agent_has_read_it() {
    let mut window = Window::new(|app| *app = scene("harbor-steered"));
    window.settle();
    // Two were added to the turn, and only what waits says so.
    let elements = window.rt.elements();
    let markers: Vec<_> = elements.iter().filter(|it| it.path.ends_with("/unread")).collect();
    assert_eq!(markers.len(), 1);
    assert_eq!(markers[0].label.as_deref(), Some(texts().steer_unread));
}

#[test]
fn messages_right_after_each_other_belong_together() {
    let mut window = Window::new(|app| *app = scene("harbor-in-a-row"));
    window.settle();
    let mut bubbles: Vec<_> =
        window.rt.elements().iter().filter(|it| it.path.ends_with("/bubble")).map(|it| it.rect).collect();
    bubbles.sort_by(|a, b| a[1].total_cmp(&b[1]));
    let [.., first, second, third, _waits] = bubbles.as_slice() else { panic!("three were sent") };
    let apart = [second[1] - first[1] - first[3], third[1] - second[1] - second[3]];
    assert!(apart.iter().all(|it| (it - 2.0).abs() < 0.6), "{apart:?}");
    // What they name is a pill with a sign, and the file leads to its place.
    for name in ["check-contrast", "theme.css", "editor", "Opus 5.6", "Hetzner"] {
        assert!(window.shows(name), "{name}");
    }
    window.press_on("theme.css", |it| it.path.ends_with("/named-1"));
    window.settle();
    assert!(window.rt.state.panel.shown.is_files());
}

#[test]
fn a_table_is_copied_as_it_is_needed() {
    let clipboard = rune::clipboard::memory();
    let mut window = Window::new(|app| *app = scene("harbor"));
    window.rt.use_clipboard(&clipboard);
    window.settle();
    let copy = |window: &mut Window, how: &str| {
        window.press_on("the button", |it| {
            it.label.as_deref() == Some(texts().copy_table) && it.role == "button"
        });
        window.settle();
        window.click(&format!("/{how}"));
        window.settle();
    };
    copy(&mut window, "csv");
    let csv = "Check,Result\nUnit tests,14 passed\nTypecheck,Clean\nBundle size,+1.2 kB";
    assert_eq!(clipboard.text().unwrap().as_str(), csv);
    copy(&mut window, "chat-apps");
    let lined_up =
        "```\nCheck        Result\n-----------  ---------\nUnit tests   14 passed\nTypecheck    Clean\n";
    let text = clipboard.text().unwrap();
    assert!(text.starts_with(lined_up), "{}", text.as_str());
}

#[test]
fn marks_lead_to_what_the_user_wrote() {
    let mut window = Window::sized((1280.0, 420.0), |app| *app = scene("harbor-code"));
    window.settle();
    let mine = |app: &crate::app::App| {
        let all = app.chat.items().iter();
        all.filter(|it| matches!(it.kind, ItemKind::User { .. }))
            .map(|it| it.id.to_string())
            .collect::<Vec<_>>()
    };
    let first = mine(&window.rt.state)[0].clone();
    let in_sight =
        |window: &Window| window.rt.elements().iter().any(|it| it.path.ends_with(&first) && it.rect[1] > 0.0);
    assert!(!in_sight(&window), "the end is shown first");
    let [x, y, ..] = window.rect("the marks", |it| it.path.ends_with("/minimap/rail/turns"));
    window.press_at(x + 4.0, y + 8.0);
    window.settle();
    assert!(in_sight(&window));
    // The card says what was said there while the pointer stays.
    assert!(window.rt.elements().iter().any(|it| it.path.contains("/told/card/")));
    window.press(Key::Escape);
}

#[test]
fn what_goes_on_in_the_background_is_listed_above_the_field() {
    let mut window = Window::new(|app| *app = scene("harbor-backgrounds"));
    window.settle();
    window.click("/face/fold");
    window.settle();
    assert!(window.shows("Review the queue for races") && window.shows(texts().stop_background));
    let count = (texts().in_background_commands)(2);
    assert!(window.shows(&count));
    let mut window = Window::new(|app| *app = scene("harbor-background"));
    window.settle();
    assert!(window.shows(texts().goes_on.trim_end_matches([' ', '·'])) && !window.shows(&count));
}

#[test]
fn a_diagram_is_drawn_and_shows_its_code_when_asked() {
    let mut window = Window::sized((1280.0, 1100.0), |app| *app = scene("harbor-diagram"));
    window.settle();
    let labelled = |window: &Window, name: &str| {
        window.rt.elements().iter().any(|it| !it.exiting && it.label.as_deref() == Some(name))
    };
    assert!(labelled(&window, texts().expand_diagram) && !window.shows("flowchart LR"));
    window.press_on("the button", |it| it.label.as_deref() == Some(texts().show_code));
    window.settle();
    assert!(!labelled(&window, texts().expand_diagram) && window.shows("flowchart LR"));
    window.press_on("the button", |it| it.label.as_deref() == Some(texts().show_diagram));
    window.settle();
    window.press_on("the diagram", |it| it.label.as_deref() == Some(texts().expand_diagram));
    window.settle();
    assert!(window.rt.state.enlarged_diagram.is_some());
    window.press(Key::Escape);
    assert!(window.rt.state.enlarged_diagram.is_none());
}

#[test]
fn formulas_are_drawn_where_the_user_wants_it() {
    let high = |window: &Window| {
        let answer = format!("/md-{}", window.rt.state.chat.items().last().unwrap().id);
        window.rect("the answer", |it| it.path.ends_with(&answer))[3]
    };
    let mut plain = Window::new(|app| {
        *app = scene("harbor-math");
        app.settings.math = false;
    });
    plain.settle();
    // The marks say which way a part reads.
    let bare = |it: &str| it.replace(['\u{2066}', '\u{2069}'], "");
    let reads = |said: &str| {
        plain.rt.elements().iter().filter_map(|it| it.text.as_deref()).any(|it| bare(it).contains(said))
    };
    assert!(reads("time: $t_n = t_0 \\cdot 2^n$, up to (t_{max}) and never for more than $5 of"));
    let before = high(&plain);

    // They are drawn elsewhere, and their source stands there until then.
    let mut drawn = Window::new(|app| *app = scene("harbor-math"));
    drawn.wait("a formula", |window| (high(window) - before).abs() > 4.0);
}

#[test]
fn a_goal_stands_above_the_field_and_can_go_on_or_be_dropped() {
    use crucible_proto::GoalState;
    let mut window = Window::new(|app| *app = scene("harbor-goal"));
    window.settle();
    assert!(
        window.shows(texts().goal_paused)
            && window.shows("184k / 500k")
            && window.shows("Every offline edit")
    );
    window.rect("the button", |it| it.path.ends_with("/goal/acts/resume"));
    window.rect("the button", |it| it.path.ends_with("/goal/acts/clear"));
    // Another thread works toward one, which its row says.
    assert!(
        window
            .rt
            .elements()
            .iter()
            .any(|it| { it.path.contains("/sidebar/") && it.text.as_deref() == Some(texts().works_on_goal) })
    );
    window.rt.update(|app, _| {
        let thread = app.open.and_then(|it| app.state.threads.get_mut(&it)).unwrap();
        thread.goal.as_mut().unwrap().state = GoalState::Complete;
    });
    window.settle();
    assert!(window.shows(texts().goal_reached));
    assert!(!window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with("/acts/resume")));
}

#[test]
fn a_long_output_is_made_as_high_as_needed() {
    let mut window = Window::sized((1280.0, 1400.0), |app| *app = scene("harbor-output"));
    window.settle();
    // Another command said something short.
    let handle = window.rt.elements().into_iter().find(|it| it.path.ends_with("/height")).unwrap().path;
    let said = handle.replace("/height", "/said");
    let high = |window: &Window| window.rect("the output", |it| it.path == said)[3];
    let first = high(&window);
    let [x, y, wide, tall] = window.rect("the handle", |it| it.path.ends_with("/height"));
    let (x, y) = (x + wide / 2.0, y + tall / 2.0);
    window.rt.pointer_move(x, y);
    window.rt.pointer_down(x, y);
    window.rt.pointer_move(x, y + 60.0);
    window.frame();
    window.rt.pointer_move(x, y + 120.0);
    window.frame();
    window.rt.pointer_up(x, y + 120.0);
    window.settle();
    assert_eq!(high(&window), first + 120.0);
    // The same with the keys, and back to how it was.
    window.press(Key::Up);
    window.settle();
    assert_eq!(high(&window), first + 104.0);
    window.press(Key::Home);
    window.settle();
    assert!(high(&window) < first);
    window.press(Key::Enter);
    window.settle();
    assert_eq!(high(&window), first);
}

#[test]
fn films_and_sounds_play_where_they_are_and_stop_out_of_sight() {
    let mut window = Window::sized((1440.0, 1600.0), |app| *app = scene("harbor-played"));
    window.settle();
    let there = |window: &Window, end: &str| {
        window.rt.elements().iter().filter(|it| !it.exiting && it.path.ends_with(end)).count()
    };
    // A sound that was sent, and one in the answer beside a film. What the system does not play says so.
    let elements = window.rt.elements();
    let said = |words: &str| {
        elements.iter().filter(|it| it.text.as_deref().is_some_and(|it| it.contains(words))).count()
    };
    let sounds = (there(&window, "/player"), said(texts().clip_no_sound));
    assert!([(2, 0), (0, 2)].contains(&sounds), "{sounds:?}");
    assert_eq!(
        (there(&window, "/clip/film"), said(texts().clip_no_film)),
        if sounds.0 == 2 { (1, 0) } else { (0, 1) }
    );
    let named = texts().play_named.replacen("{}", "crucible-demo-checkout.mp4", 1);
    let films = |window: &Window| {
        window.rt.elements().iter().filter(|it| !it.exiting && it.label.as_deref() == Some(&named)).count()
    };
    assert_eq!(films(&window), 2, "in the message and in the field");
    // A press shows it large and plays it, and it stops when that is closed.
    let film = window.rt.state.attached()[0].clone();
    window.rt.update(|app, _| app.enlarge(film.clone()));
    window.settle();
    assert_eq!(there(&window, "/shown/clip"), 1);
    window.press(Key::Escape);
    window.settle();
    assert!(window.rt.state.enlarged.is_none() && !window.rt.state.previews.sounds());
    // Nothing is kept of a conversation that nobody looks at.
    window.rt.update(|app, _| {
        app.attached.clear();
        app.show_page(crate::settings::Page::General);
    });
    window.settle();
    window.rt.update(|app, _| app.new_thread(None));
    window.settle();
    assert_eq!(window.rt.state.previews.kept(), 0);
}

#[test]
fn a_film_fills_the_screen_and_plays_faster() {
    let mut window = Window::sized((1440.0, 1600.0), |app| *app = scene("harbor-played"));
    window.settle();
    let there = |window: &Window, end: &str| {
        window.rt.elements().iter().filter(|it| !it.exiting && it.path.ends_with(end)).count()
    };
    if there(&window, "/clip/film") == 0 {
        // The system plays none, so there is nothing to make larger or faster.
        return assert!(window.shows(texts().clip_no_film));
    }
    window.click("/clip/film/controls/first/speed");
    window.settle();
    let faster = format!("1{}25×", texts().decimal_point);
    assert!(window.shows(&faster));
    window.click("/clip/film/controls/first/full");
    window.settle();
    // Only one of the two has controls, and they still know how fast it plays.
    assert_eq!((there(&window, "/all/film"), there(&window, "/film/controls")), (1, 1));
    assert!(window.shows(&faster));
    let film = window.rect("the film", |it| it.path.ends_with("/all/film"));
    assert_eq!(film[2], 1440.0);
    window.press(Key::Escape);
    window.settle();
    assert_eq!((there(&window, "/all/film"), there(&window, "/clip/film/controls")), (0, 1));
}
