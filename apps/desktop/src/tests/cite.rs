//! Parts of answers in a message.

use crucible_proto::{ItemKind, LONGEST_COMMENT, quotes_in};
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
    // Nothing has to be said about it.
    window.press(Key::Enter);
    window.settle();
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
        window.press(Key::Text("too short".into()));
        window.press(Key::Enter);
        window.settle();
        window.press(Key::Text("say why".into()));
        window.press(Key::Enter);
        window.until(|app| app.chat.asked().len() == 2 && !app.chat.working());
        window.settle();
        assert!(window.shows("too short"));
        window.rt.update(|_, tx| tx.scroll_into_view("named-0"));
        window.settle();
        window.press_on("the quote", |it| it.path.contains("/bubble") && it.path.ends_with("/named-0"));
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

#[test]
fn what_is_said_about_a_quote_goes_with_it() {
    let mut window = Window::new(|app| *app = scene("harbor"));
    window.settle();
    window.rt.update(|app, _| app.rewrite("Look".to_owned()));
    let quote = |window: &Window| quotes_in(&window.rt.state.written_text()).pop().map(|it| it.1);
    let named =
        |window: &Window, name: &str| window.rt.elements().iter().any(|it| it.label.as_deref() == Some(name));

    // Whoever leaves a new one did not want to cite.
    select(&mut window);
    window.click("/cite/words");
    window.settle();
    assert!(quote(&window).is_some() && named(&window, texts().cite_comment));
    window.press(Key::Escape);
    window.settle();
    assert_eq!(window.rt.state.written_text(), "Look");
    assert!(!there(&window) && !named(&window, texts().cite_comment));

    let item = select(&mut window);
    window.click("/cite/words");
    window.settle();
    window.press(Key::Text("Is 100% (really) right?".into()));
    window.press(Key::Enter);
    window.settle();
    let said = quote(&window).unwrap();
    assert_eq!((said.item, said.comment.as_str()), (item, "Is 100% (really) right?"));
    // The field has the keyboard again, behind the quote.
    window.press(Key::Text("now".into()));
    assert!(window.rt.state.written_text().ends_with(") now"));

    // The pen at the chip changes it, and leaving that changes nothing.
    window.click("/main-comment-0");
    window.settle();
    window.press(Key::Text(" No.".into()));
    window.press(Key::Escape);
    window.settle();
    assert_eq!(quote(&window), Some(said));
    window.click("/main-comment-0");
    window.settle();
    window.press(Key::Text(" Yes.".into()));
    window.click("/save");
    window.settle();
    assert!(quote(&window).unwrap().comment.ends_with("right? Yes."));
    assert!(window.rt.state.written_text().ends_with(") now"));

    // One that is too long stays until it is shorter.
    window.click("/main-comment-0");
    window.settle();
    window.press(Key::Text("a".repeat(LONGEST_COMMENT)));
    window.press(Key::Enter);
    window.settle();
    assert!(window.shows(texts().shorten_comment));
}

#[test]
fn changed_lines_go_into_the_message_with_or_without_words() {
    let mut window = Window::new(|app| *app = scene("changes"));
    window.settle();
    let mut quote = |row: &str, words: &str| {
        let end = format!("/{row}/number");
        window.press_on(&end, |it| it.path.ends_with(&end));
        window.settle();
        window.click(&format!("/{row}/comment"));
        window.settle();
        if !words.is_empty() {
            window.press(Key::Text(words.into()));
        }
        window.click("/actions/quote");
        window.settle();
        assert!(window.rt.state.review.comments().is_empty() && window.rt.state.review.written().is_none());
        window.rt.state.written_text()
    };
    let kept = quote("df1.c6", "");
    let found = crucible_proto::file_quotes_in(&kept);
    assert!(matches!(found.as_slice(), [(_, it)] if it.lines.0 == it.lines.1), "{kept}");
    // Lines that are gone cannot be led to, so they are written out.
    let gone = quote("df1.o3", "Why?");
    assert!(gone.contains(&format!("({}):", texts().before)) && gone.trim_end().ends_with("Why?"), "{gone}");
}
