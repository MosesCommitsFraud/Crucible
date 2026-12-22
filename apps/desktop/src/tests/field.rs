//! The field that messages are written in.

use rune::ClipboardContent;

use super::*;

const INPUT: &str = "/line/text/input";

fn writing(words: &str) -> Window {
    let mut window = Window::new(|app| {
        *app = scene("harbor-files");
        app.rewrite("");
    });
    window.settle();
    window.click(INPUT);
    write(&mut window, words);
    window.settle();
    window
}

/// Puts it there with the caret at its end.
fn write(window: &mut Window, words: &str) {
    let words = words.to_owned();
    window.rt.update(move |app, _| {
        let draft = app.draft_mut();
        draft.replace_text(words.as_str());
        draft.set_caret(words.len());
    });
    window.frame();
}

fn shift() -> Mods {
    Mods { shift: true, ..Mods::default() }
}

#[test]
fn lists_go_on_in_the_next_line() {
    let mut window = writing("- one");
    window.rt.key(KeyEvent { key: Key::Enter, mods: shift() });
    window.press(Key::Text("two".into()));
    window.press(Key::Tab);
    assert_eq!(window.rt.state.draft().text, "- one\n  - two");
    window.rt.key(KeyEvent { key: Key::Tab, mods: shift() });
    window.frame();
    assert_eq!(window.rt.state.draft().text, "- one\n- two");
    // Enter alone still sends.
    let open = window.rt.state.open;
    window.press(Key::Enter);
    assert_eq!((window.rt.state.open, window.rt.state.draft().text.as_str()), (open, ""));
}

#[test]
fn enter_stays_in_code_and_control_sends_it() {
    let mut window = writing("```rs");
    window.press(Key::Enter);
    window.press(Key::Text("fn main() {}".into()));
    window.press(Key::Enter);
    let text = window.rt.state.draft().text.clone();
    assert!(text.starts_with("```rs\nfn main() {}\n"), "{text}");
    window.rt.key(KeyEvent { key: Key::Enter, mods: Mods { cmd: true, ..Mods::default() } });
    window.frame();
    assert_eq!(window.rt.state.draft().text, "");
}

#[test]
fn marks_are_set_with_keys() {
    let mut window = writing("the last write");
    window.command('a');
    for (key, seen) in [('b', "**the last write**"), ('b', "the last write"), ('e', "`the last write`")] {
        window.command(key);
        assert_eq!(window.rt.state.draft().text, seen);
    }
    // Without the setting the keys belong to the window and Enter makes a plain line.
    window.rt.state.settings.rich_text = false;
    write(&mut window, "- a");
    window.rt.key(KeyEvent { key: Key::Enter, mods: shift() });
    window.frame();
    assert_eq!(window.rt.state.draft().text, "- a\n");
}

#[test]
fn a_task_is_ticked_with_a_press() {
    let mut window = writing("- [ ] Tests\n- [ ] Notes\n\nend");
    let label = texts().task_checkbox.replace("{}", "Notes");
    let named = |it: &ElementInfo| it.role == "checkbox" && it.label.as_deref() == Some(&label);
    window.press_on("the box", named);
    assert_eq!(window.rt.state.draft().text, "- [ ] Tests\n- [x] Notes\n\nend");
    window.settle();
    window.press_on("the box", named);
    assert_eq!(window.rt.state.draft().text, "- [ ] Tests\n- [ ] Notes\n\nend");
}

#[test]
fn a_file_stands_in_the_message_by_its_name() {
    let mut window = writing("See ");
    window.press(Key::Text("@queue".into()));
    window.settle();
    window.press(Key::Enter);
    window.press(Key::Text("now".into()));
    assert_eq!(window.rt.state.draft().text, "See queue.ts now");
    assert_eq!(window.rt.state.written_text(), "See @src/offline/queue.ts now");
    // It goes as a whole.
    for _ in 0..5 {
        window.press(Key::Backspace);
    }
    assert_eq!(window.rt.state.written_text(), "See ");
}

#[test]
fn what_was_named_is_kept_with_a_draft() {
    let mut app = scene("harbor-files");
    app.rewrite("See @src/offline/queue.ts and $check-contrast now");
    assert_eq!(app.draft().text, "See queue.ts and check-contrast now");
    let open = app.open;
    assert_eq!(app.draft_of(open).as_deref(), Some("See @src/offline/queue.ts and $check-contrast now"));
    assert_eq!(app.take_draft(open), "See @src/offline/queue.ts and $check-contrast now");
}

#[test]
fn the_language_of_code_is_chosen_from_a_list() {
    let mut window = writing("```ts title\nlet a;\n```\n");
    let label = texts().code_language.replace("{}", "TypeScript");
    window.press_on("the language", |it| it.label.as_deref() == Some(&label));
    window.settle();
    let list = window.rect("the list", |it| it.path.ends_with("/list"));
    let chosen = window.rect("what is chosen", |it| it.path.ends_with("/tick"));
    assert!(chosen[1] >= list[1] && chosen[1] + chosen[3] <= list[1] + list[3], "{chosen:?} in {list:?}");
    window.press(Key::Text("rus".into()));
    window.settle();
    window.press(Key::Enter);
    window.settle();
    assert_eq!(window.rt.state.draft().text, "```rust title\nlet a;\n```\n");
    assert!(window.rt.state.draft().focused, "one goes on writing");
}

#[test]
fn a_thread_is_named_by_its_title() {
    let mut window = writing("");
    window.rt.state.language = rune::system_languages().into_iter().next();
    let open = window.rt.state.open;
    window.press(Key::Text("As in @flaky".into()));
    window.settle();
    window.press(Key::Enter);
    window.settle();
    let app = &window.rt.state;
    let written = app.written_text();
    let (_, named) = crucible_proto::threads_in(&written).pop().expect("it is named");
    assert_eq!(app.state.threads[&named.thread].title, named.title);
    assert!(app.draft().text.starts_with("As in Fix the flaky check"), "{}", app.draft().text);

    // Gone, it is said instead of leading nowhere.
    window.rt.update(|app, tx| app.open_named(Some(named.thread), tx));
    window.settle();
    assert_eq!(window.rt.state.open, Some(named.thread));
    assert_ne!(window.rt.state.open, open);
    window.rt.update(|app, tx| app.open_named(None, tx));
    window.settle();
    assert!(window.shows(texts().thread_gone));
}

#[test]
fn a_long_paste_becomes_a_file() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        let long = "a line\n".repeat(5_000);
        for name in ["pasted-text.txt", "pasted-text-2.txt"] {
            window.rt.update(|app, _| assert!(app.paste(&ClipboardContent::new(&*long))));
            window.until(|app| app.attached().iter().any(|it| it.name == name));
        }
        let app = &window.rt.state;
        assert!(app.draft().text.is_empty());
        assert!(app.attached().iter().all(|it| !it.image));
        assert_eq!(std::fs::read_to_string(&app.attached()[0].path).unwrap(), long);
        window.rt.update(|app, _| {
            app.pastes_text = true;
            assert!(!app.paste(&ClipboardContent::new(&*long)), "the field takes it");
            assert!(!app.pastes_text);
        });
        assert_eq!(window.rt.state.attached().len(), 2);
    });
}
