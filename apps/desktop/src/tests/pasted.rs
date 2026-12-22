//! Keys that are pasted into a message: they wait, the daemon keeps them, and the message only names their files.

use crucible_proto::kept_keys_in;
use rune::ClipboardContent;

use super::{Window, scene, texts, with_daemon};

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
        window.click("/actions/secure");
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
        window.click("/keys/pasted-key-2-trigger/key-2");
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
fn no_key_that_waits_is_written_down() {
    let mut window = Window::new(|app| *app = scene("pasted-keys"));
    window.settle();
    let app = &window.rt.state;
    let drafts = app.draft_of(app.open).unwrap_or_default();
    assert!(!drafts.contains("made-up") && !app.written_text().contains("made-up"));
}
