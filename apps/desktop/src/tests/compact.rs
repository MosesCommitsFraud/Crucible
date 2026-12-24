//! Summing up conversations that nothing happened in for a while.

use crucible_proto::{AccountSetup, COMPACT, Context, Idle, ItemKind, TurnState, Usage};
use rune::TextEdit;

use super::{Window, scene, texts, with_daemon};
use crate::app::App;
use crate::settings::Page;

fn there(window: &Window, path: &str) -> bool {
    window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with(path))
}

#[test]
fn a_conversation_the_provider_forgot_is_summed_up_before_the_next_message() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        window.send("say one");
        window.until(|app| app.chat.last_turn().is_some_and(|it| it.state == TurnState::Finished));
        window.settle();
        assert!(!there(&window, "/controls/compact"));
        // The conversation became long, and that was a while ago.
        let thread = window.rt.state.open.unwrap();
        window.rt.update(|app, _| {
            let context = Some(Context { used: 412_300, size: None, compacts: None });
            let turn = app.state.turns.get_mut(&thread).unwrap();
            turn.usage = Some(Usage { context, kept: Some(1), ..Usage::default() });
        });
        window.settle();
        assert!(there(&window, "/controls/compact"));
        window.send("say two");
        window.until(|app| {
            let turns = app.chat.turns();
            turns.len() == 3 && turns.iter().all(|it| it.state == TurnState::Finished)
        });
        window.settle();
        let turns = window.rt.state.chat.turns();
        assert!(turns[1].compacts && turns[1].on_its_own && !turns[2].compacts);
        // Nobody sees a message they did not write.
        let items = window.rt.state.chat.items();
        assert!(items.iter().all(|it| !matches!(&it.kind, ItemKind::User { text, .. } if text == COMPACT)));
        assert!(window.shows(texts().compacted_first));
        assert_eq!(window.rt.state.chat.asked().len(), 2);
        assert!(!there(&window, "/controls/compact"));
    });
}

#[test]
fn the_card_sums_a_conversation_up_at_once() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        window.send("say one");
        window.until(|app| app.chat.last_turn().is_some_and(|it| it.state == TurnState::Finished));
        window.until(App::can_compact);
        window.rt.update(|app, _| app.compact_now());
        window.until(|app| {
            let turns = app.chat.turns();
            turns.len() == 2 && turns.iter().all(|it| it.state == TurnState::Finished)
        });
        assert!(window.rt.state.chat.turns()[1].compacts);
    });
}

#[test]
fn the_user_can_keep_everything_and_switch_it_off() {
    let mut window = Window::new(|app| *app = scene("compact"));
    window.settle();
    let label = |window: &Window| {
        let send = window.rt.elements().into_iter().find(|it| it.path.ends_with("/controls/send")).unwrap();
        send.label.unwrap()
    };
    assert_eq!(label(&window), texts().compact_and_send);
    assert!(window.shows(texts().compacted_idle) && window.shows("412k"));
    window.click("/controls/compact");
    window.settle();
    assert_eq!(label(&window), texts().send);
    assert!(window.shows(texts().compact_keep));
    window.click("/controls/compact");
    window.settle();
    assert_eq!(label(&window), texts().compact_and_send);

    // What is written by hand is not asked for twice.
    window.rt.update(|app, _| *app.draft_mut() = TextEdit::new(COMPACT));
    window.settle();
    assert_eq!(label(&window), texts().send);

    window.rt.update(|app, _| app.state.terms.idle = Idle::Never);
    window.settle();
    assert!(!there(&window, "/controls/compact"));

    // An account can have a rule of its own.
    window.rt.update(|app, _| {
        let account = app.accounts.iter_mut().find(|it| it.provider == "claude").unwrap();
        account.setup =
            Some(Box::new(AccountSetup { idle: Some(Idle::Returning), ..AccountSetup::default() }));
        *app.draft_mut() = TextEdit::new("Go on");
    });
    window.settle();
    assert!(there(&window, "/controls/compact"));
}

#[test]
fn when_conversations_are_summed_up_is_a_choice() {
    with_daemon(|profile| {
        let mut window = Window::connected(profile);
        window.rt.update(|app, _| app.show_page(Page::Agents));
        window.until(|app| app.agents.care.upkeep.is_some());
        window.settle();
        window.choose("compact-idle", 1);
        window.until(|app| app.state.terms.idle == Idle::Expiring);
        window.settle();
        window.click("/compact-idle/about/named/reset");
        window.until(|app| app.state.terms.idle == Idle::Returning);
    });
}

#[test]
fn a_new_session_has_nothing_to_sum_up() {
    let mut window = Window::new(|app| *app = scene("compact"));
    window.settle();
    assert!(window.rt.state.compactable().is_some());
    window.rt.update(|app, _| app.rewrite(""));
    window.send("/clear");
    window.settle();
    assert!(window.shows(texts().clears) && window.rt.state.compactable().is_none());
}
