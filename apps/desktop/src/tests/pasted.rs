//! Keys that are pasted into a message: they wait, the daemon keeps them, and the message only names their files.

use crucible_client::Update;
use crucible_proto::{Event, Request, RequestId, RequestKind, SecretWish, TurnId, kept_keys_in};
use rune::ClipboardContent;

use super::{Window, scene, texts, with_daemon};
use crate::app::App;
use crate::link::News;

fn there(window: &Window, end: &str) -> bool {
    window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with(end))
}

/// Put together here, so that nobody takes it for a real one.
fn key() -> String {
    format!("ghp_{}", "aB3dEF6h".repeat(5).split_at(36).0)
}

#[test]
fn a_pasted_key_only_gets_into_the_message_as_a_file() {
    with_daemon(|profile| {
        let texts = texts();
        let mut window = Window::connected(profile);
        window.rt.update(|app, tx| {
            app.free = true;
            app.write(tx);
            assert!(app.paste(&ClipboardContent::new(format!("Use these:\nDEPLOY_KEY={}\nPORT=80", key()))));
        });
        window.settle();
        let app = &window.rt.state;
        assert_eq!(app.written_text(), "Use these:\nPORT=80");
        assert!(!app.can_send() && app.keys_block(texts) == Some(texts.keys_wait));
        assert!(window.shows("DEPLOY_KEY") && window.shows(texts.secure_key));
        window.click("/foot/secure");
        window.until(|app| app.waiting_keys().is_empty());
        let app = &window.rt.state;
        let written = app.written_text();
        let kept = kept_keys_in(&written).pop().unwrap().1;
        assert!(written.starts_with("Use these:\nPORT=80 DEPLOY_KEY (saved in") && !written.contains(&key()));
        assert_eq!((kept.name.as_str(), std::fs::read_to_string(&kept.file).unwrap()), ("DEPLOY_KEY", key()));
        assert_eq!(app.draft().text, "Use these:\nPORT=80 DEPLOY_KEY ");
        assert!(app.keys_block(texts).is_none());
        // Another of that name has to get one of its own first.
        window
            .rt
            .update(|app, _| assert!(app.paste(&ClipboardContent::new(format!("DEPLOY_KEY={}", key())))));
        window.settle();
        assert_eq!(window.rt.state.keys_block(texts), Some(texts.keys_named_twice));
        window.click("/pasted-key-2-trigger/key-2");
        window.settle();
        assert!(window.shows(texts.key_twice));
        window.click("/twice/replace");
        window.settle();
        assert_eq!(window.rt.state.draft().text.trim_end(), "Use these:\nPORT=80");
        assert_eq!(window.rt.state.keys_block(texts), Some(texts.keys_wait));
    });
}

#[test]
fn a_key_is_shown_renamed_and_pasted_as_it_is_only_when_the_user_says_so() {
    let texts = texts();
    let mut window = Window::new(|app| *app = scene("pasted-key-details"));
    window.settle();
    let key = "made-up-openrouter_api_key";
    assert!(!window.shows(key) && window.shows("•••• •••• _key"));
    window.click("/value/see");
    window.settle();
    assert!(window.shows(key));
    window.click("/buttons/plain");
    window.settle();
    assert!(window.shows(texts.key_in_chat) && !window.rt.state.written_text().contains(key));
    window.click("/buttons/cancel");
    window.settle();
    window.click("/buttons/plain");
    window.settle();
    window.click("/buttons/act");
    window.settle();
    let app = &window.rt.state;
    assert!(app.written_text().ends_with(key) && app.waiting_keys().is_empty());
    assert!(!there(&window, "/keys"));
}

#[test]
fn a_key_is_added_on_purpose() {
    with_daemon(|profile| {
        let texts = texts();
        let mut window = Window::connected(profile);
        window.rt.update(|app, tx| {
            app.free = true;
            app.write(tx);
            app.add_key(tx);
        });
        window.settle();
        assert!(window.shows(texts.add_key));
        // It gets its usual name by itself.
        window.press(rune::Key::Text(key()));
        window.settle();
        let adding = window.rt.state.pasted.adding.as_ref().unwrap();
        assert_eq!((adding.name.text.as_str(), adding.value.text.clone()), ("GITHUB_TOKEN", key()));
        assert!(!window.shows(&key()), "it stays hidden");
        window.click("/buttons/act");
        window.until(|app| app.pasted.adding.is_none() && app.waiting_keys().is_empty());
        let written = window.rt.state.written_text();
        assert_eq!(kept_keys_in(&written).pop().unwrap().1.name, "GITHUB_TOKEN");
    });
}

#[test]
fn a_key_stays_with_the_new_thread_it_was_pasted_into() {
    with_daemon(|profile| {
        let texts = texts();
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        let paste = |app: &mut App, name: &str| {
            assert!(app.paste(&ClipboardContent::new(format!("{name}={}", key()))));
        };
        window.rt.update(|app, _| {
            let project = app.project();
            app.rewrite("Deploy it".to_owned());
            paste(app, "FIRST_KEY");
            let (first, number) = (app.writing_id(), app.waiting_keys()[0].number);
            app.new_thread(project);
            assert!(app.waiting_keys().is_empty() && app.keys_block(texts).is_none());
            // One that has nothing but a key is there still, but no key is ever kept for the next start.
            paste(app, "SECOND_KEY");
            app.new_thread(project);
            assert_eq!((app.listed_unsent().len(), app.kept_unsent().len()), (2, 1));
            // The daemon may have kept it by the time that another one is written.
            app.key_kept(Some(first), number, Ok("/keys/first".into()));
            assert!(app.written_text().is_empty());
            app.open_unsent(first);
            assert!(
                app.waiting_keys().is_empty() && app.written_text().starts_with("Deploy it FIRST_KEY (saved")
            );
            paste(app, "THIRD_KEY");
            app.new_thread(project);
            app.open_unsent(first);
            assert_eq!(app.waiting_keys().len(), 1);
            app.discard_unsent(first);
            assert!(app.waiting_keys().is_empty());
            app.undo();
            assert_eq!(app.waiting_keys()[0].name, "THIRD_KEY");
        });
    });
}

#[test]
fn no_key_that_waits_is_written_down() {
    let mut window = Window::new(|app| *app = scene("pasted-keys"));
    window.settle();
    let app = &window.rt.state;
    let drafts = app.draft_of(app.open).unwrap_or_default();
    assert!(!drafts.contains("made-up") && !app.written_text().contains("made-up"));
}

/// The agent of the open thread asks for something.
fn wants(window: &mut Window, wish: SecretWish) -> RequestId {
    let app = &mut window.rt.state;
    let (id, thread) = (RequestId::new(), app.open.expect("a thread is open"));
    let kind = RequestKind::Secret(wish);
    let request = Request { id, thread, turn: TurnId::new(), generation: 1, native: "1".into(), kind };
    let event = Event::RequestOpened(request);
    window.rt.update(move |app, _| app.hear(News::from(Update::Event { seq: 90, event })));
    window.settle();
    id
}

#[test]
fn an_agent_gets_what_it_asks_for_only_from_the_card() {
    let texts = texts();
    let mut window = Window::new(|app| *app = scene("secret-wish"));
    window.settle();
    assert!(window.shows("GitHub webhook secret") && window.shows(texts.save_secret));
    // What is written meanwhile is a message, and no key decides about it.
    assert!(window.rt.state.asked().is_none() && window.rt.state.decides().is_none());
    window.rt.update(|app, _| assert!(app.fill_wish("made-up")));
    window.settle();
    let id = window.rt.state.state.requests.values().next().unwrap().id;
    assert!(!window.rt.state.wishes.is_shown(id, ""));
    window.click("/see");
    window.settle();
    assert!(window.rt.state.wishes.is_shown(id, ""));
    // There is no other place for a second one.
    window.rt.update(|app, _| assert!(!app.fill_wish("another")));
    window.click("/access");
    window.settle();
    assert!(window.shows(texts.keys_kept_apart));
}

#[test]
fn a_pasted_key_goes_to_the_agent_that_waits_for_it() {
    with_daemon(|profile| {
        let texts = texts();
        let mut window = Window::connected(profile);
        window.rt.update(|app, tx| {
            app.free = true;
            app.write(tx);
            app.rewrite("say hello".to_owned());
            app.send();
        });
        window.until(|app| {
            app.open.is_some_and(|it| app.state.threads.contains_key(&it)) && !app.chat.working()
        });
        let request = wants(&mut window, crate::demo::pasted::hook());
        window.rt.update(|app, _| assert!(app.paste(&ClipboardContent::new(key()))));
        window.settle();
        assert!(window.rt.state.waiting_keys().is_empty() && window.rt.state.written_text().is_empty());
        // The daemon knows of no such request, so what was typed stays for another try.
        window.click("/buttons/save");
        window.wait("the refusal", |window| window.shows(texts.secret_not_given));
        window.rt.update(|app, _| assert!(!app.fill_wish("another")));
        let thread = window.rt.state.open.unwrap();
        window.rt.update(move |app, _| {
            app.hear(News::from(Update::Event { seq: 91, event: Event::RequestClosed { thread, request } }))
        });
        window.settle();
        assert!(!window.shows(texts.save_secret));
    });
}
