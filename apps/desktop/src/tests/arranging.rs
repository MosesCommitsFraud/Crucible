//! What the rows of threads show, and the dialog where the user says so.

use super::*;
use crate::overview::Section;
use crate::sidebar::layout::{Line, Part};

fn dialog() -> Window {
    let mut window = Window::sized((1280.0, 1200.0), |app| {
        *app = scene("one-list");
        app.page = Some(Page::Appearance);
        app.arrange_rows();
    });
    window.settle();
    window
}

fn has(window: &Window, end: &str) -> bool {
    window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with(end))
}

fn parts(window: &Window, line: Line) -> Vec<Part> {
    window.rt.state.list.layout.on(line).iter().map(|it| it.part).collect()
}

#[test]
fn a_part_goes_where_it_is_dragged() {
    let mut window = dialog();
    let open = window.rt.state.open.unwrap();
    assert!(!has(&window, &format!("/{open}/about/branch")));
    // Onto the empty end of the line in the middle.
    window.drag_and("/piece-branch-0", "/middle", 0.5, |window| {
        assert!(has(window, "/middle/lane/chips/goes-here"));
        assert_eq!(parts(window, Line::Middle), [Part::Title], "nothing moves before it is let go");
    });
    assert_eq!(parts(&window, Line::Middle), [Part::Title, Part::Branch]);
    assert!(has(&window, &format!("/{open}/second/branch")) && !has(&window, "/goes-here"));
    // A row always has its title.
    window.drag("/piece-title-0", "/hidden", 0.5);
    assert_eq!(window.rt.state.list.layout.titled(), Line::Middle);
    window.drag("/piece-environment-0", "/hidden", 0.5);
    assert!(!has(&window, &format!("/{open}/about/machine")));

    window.click("/buttons/reset");
    window.settle();
    assert!(window.rt.state.list.layout.is_usual());
    window.rt.update(|app, _| app.list.layout.put((Part::Branch, 0), Line::Top, 0));
    window.settle();
    window.click("/buttons/done");
    window.settle();
    assert!(!has(&window, "/lanes") && window.rt.state.page == Some(Page::Appearance));

    // All settings going back to the usual takes the rows along.
    window.rt.update(|app, _| app.show_page(Page::General));
    window.settle();
    window.click("/slot/restore");
    window.settle();
    window.click("/buttons/act");
    window.settle();
    assert!(window.rt.state.list.layout.is_usual());
}

#[test]
fn the_arrows_move_the_part_with_the_focus() {
    let mut window = dialog();
    window.rt.update(|_, tx| tx.focus("piece-projectname-0", true));
    window.settle();
    window.press(Key::Right);
    assert_eq!(parts(&window, Line::Top)[1..3], [Part::Spacer, Part::ProjectName]);
    window.press(Key::Down);
    window.settle();
    assert_eq!(parts(&window, Line::Middle), [Part::Title, Part::ProjectName]);
    // It kept the focus on the way.
    window.press(Key::Left);
    assert_eq!(parts(&window, Line::Middle), [Part::ProjectName, Part::Title]);

    window.click("/layout/heading/add");
    window.settle();
    assert_eq!(parts(&window, Line::Bottom).last(), Some(&Part::Spacer));
    let added = window.rt.state.list.layout.on(Line::Bottom).last().unwrap().key();
    window.rt.update(move |_, tx| tx.focus(format!("piece-spacer-{}", added.1), true));
    window.settle();
    window.press(Key::Down);
    window.settle();
    assert!(window.rt.state.list.layout.find(added).is_none(), "a spacer that is hidden is gone");
    window.press(Key::Left);
    assert_eq!(parts(&window, Line::Bottom).last(), Some(&Part::Issues), "the one before it goes on");
}

#[test]
fn a_part_can_show_only_its_sign_and_all_rows_can_be_as_high() {
    let mut window = dialog();
    let open = window.rt.state.open.unwrap();
    // Two lines that nobody arranged show what a thread waits for instead.
    let shown = |window: &Window, end: &str| {
        let elements = window.rt.elements();
        elements.iter().any(|it| it.path.contains(&format!("/{open}/")) && it.path.ends_with(end))
    };
    assert!(shown(&window, "/detail/said") && !shown(&window, "/about/machine/name"));
    // Beside a branch this computer is only a sign.
    window.rt.update(|app, _| app.list.layout.put((Part::PullRequest, 0), Line::Hidden, 0));
    window.settle();
    assert!(!has(&window, &format!("/{open}/about/machine/name")));
    window.rt.update(|app, _| app.list.layout.put((Part::Branch, 0), Line::Hidden, 0));
    window.settle();
    assert!(has(&window, &format!("/{open}/about/machine/name")));
    window.click("/forms-environment-trigger");
    window.settle();
    window.click("/other");
    window.settle();
    assert!(!has(&window, &format!("/{open}/about/machine/name")));

    // Without anything to show the last line folds, unless all are to be as high.
    let high = |window: &Window| window.rect("thread", |it| it.path.ends_with(&format!("/{open}/{open}")))[3];
    window.rt.update(|app, _| app.list.layout.put((Part::Environment, 0), Line::Hidden, 0));
    window.settle();
    assert_eq!(high(&window), size::THREAD_CARD - 18.0);
    window.click("/choices/level");
    window.settle();
    assert_eq!(high(&window), size::THREAD_CARD);
}

#[test]
fn the_layout_is_kept_and_an_older_second_line_is_taken_over() {
    let app = scene("one-list");
    assert!(!app.kept().rows.has(Part::Step));
    let mut kept = app.kept();
    kept.rows.put((Part::Step, 0), Line::Top, 0);
    let again: crate::memory::Kept = serde_json::from_slice(&serde_json::to_vec(&kept).unwrap()).unwrap();
    assert_eq!(again.rows, kept.rows);

    let older = |line: &str| {
        let folder = tempfile::tempdir().unwrap();
        let kept = serde_json::json!({ "settings": { "second_line": line } });
        std::fs::write(folder.path().join("window.json"), kept.to_string()).unwrap();
        let mut app = App::new();
        app.remember(folder.path()).unwrap();
        (app.settings.two_lines, app.list.layout.has(Part::Branch), app.settings.below)
    };
    assert_eq!([older("nothing"), older("branch")], [(false, true, None), (true, true, None)]);
}

#[test]
fn what_was_unfolded_in_the_list_is_so_after_a_restart() {
    let mut before = App::new();
    before.list.folded.insert(Section::Needs);
    before.list.settled = true;
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("window.json"), serde_json::to_vec(&before.kept()).unwrap()).unwrap();
    let mut app = App::new();
    assert!(app.list.folded.is_empty());
    app.remember(folder.path()).unwrap();
    assert_eq!(app.list.folded, before.list.folded);
    assert_eq!((app.list.settled, app.list.snoozed), (true, false));
}
