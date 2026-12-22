//! Parts of answers in a message.

use crucible_proto::{ItemKind, quotes_in};
use rune::Key;

use super::{Window, scene, texts, with_daemon};
use crate::app::App;

/// An answer of the open thread, and a word that is in it in plain letters.
fn answer(app: &App) -> (crucible_proto::ItemId, String) {
    let found = app.chat.items().iter().rev().find_map(|it| match &it.kind {
        ItemKind::Text { text } => {
            let word = text.split(' ').find(|it| it.len() > 3 && it.chars().all(char::is_alphabetic))?;
            Some((it.id, word.to_owned()))
        }
        _ => None,
    });
    found.expect("there is an answer")
}

fn there(window: &Window) -> bool {
    window.rt.elements().iter().any(|it| it.path.ends_with("/cite/words"))
}

/// Selects all of the newest answer, as a keyboard does.
fn select(window: &mut Window) -> crucible_proto::ItemId {
    let (item, _) = answer(&window.rt.state);
    let shown = window.rt.elements().into_iter().find(|it| it.path.ends_with(&format!("/md-{item}")));
    let path = shown.expect("the answer is shown").path;
    window.rt.update(|_, tx| tx.select_all_text(path));
    window.settle();
    item
}

#[test]
fn a_part_of_an_answer_goes_into_the_message() {
    let mut window = Window::new(|app| *app = scene("harbor"));
    window.settle();
    assert!(!there(&window));
    window.rt.update(|app, _| app.rewrite("Look at @src/sync.ts "));
    let item = select(&mut window);
    window.click("/cite/words");
    window.settle();
    assert!(!there(&window));
    let written = window.rt.state.written_text();
    assert!(written.starts_with("Look at @src/sync.ts ["), "{written}");
    let (_, quote) = quotes_in(&written).pop().unwrap();
    assert_eq!(quote.item, item);
    // It is taken away as one.
    window.press(Key::Backspace);
    window.press(Key::Backspace);
    window.settle();
    assert_eq!(window.rt.state.written_text(), "Look at @src/sync.ts ");
}

#[test]
fn what_is_sent_shows_the_quote_and_leads_back() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        window.send("say The sky is blue");
        window.until(|app| !app.chat.working() && app.chat.items().len() > 1);
        window.settle();
        let item = select(&mut window);
        window.click("/cite/words");
        window.press(Key::Text("say why".into()));
        window.press(Key::Enter);
        window.until(|app| app.chat.asked().len() == 2 && !app.chat.working());
        window.settle();
        window.click("/quote-0");
        window.settle();
        assert_eq!(window.rt.state.chat.sought(), Some(item));

        // A side chat begins with it in its field, and nothing is sent.
        select(&mut window);
        window.click("/cite/aside");
        window.until(|app| app.aside().is_some());
        window.settle();
        let app = &window.rt.state;
        let side = app.aside().unwrap();
        assert!(side.title.is_empty() && app.draft_of(Some(side.id)).is_some_and(|it| it.starts_with('[')));
        assert!(app.draft().text.is_empty());
        assert!(!there(&window));
    });
}

#[test]
fn a_reply_says_which_answer_it_is_about() {
    let mut window = Window::new(|app| *app = scene("harbor"));
    window.settle();
    let answer = |app: &App| {
        let texts = app.chat.items().iter().rev().find(|it| matches!(it.kind, ItemKind::Text { .. }));
        texts.map(|it| it.id).unwrap()
    };
    window.rt.update(|app, tx| {
        let item = answer(app);
        app.reply_to(item, tx);
    });
    window.settle();
    assert!(window.shows(texts().replying_to));
    window.rt.update(|app, _| {
        let sent = app.with_reply("Why?".into());
        let quotes = quotes_in(&sent);
        assert_eq!((quotes.len(), quotes[0].1.item), (1, answer(app)));
        assert!(sent.ends_with(") Why?") && !quotes[0].1.text.contains("**"));
        assert_eq!(app.with_reply("Again".into()), "Again");
    });
    window.settle();
    assert!(!window.shows(texts().replying_to));

    window.rt.update(|app, tx| app.reply_to(answer(app), tx));
    window.settle();
    window.click("/reply/leave");
    window.settle();
    assert!(!window.shows(texts().replying_to));
}
