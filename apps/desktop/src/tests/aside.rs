//! Side chats, and the threads of agents in the tab beside the chat.

use crucible_proto::ItemKind;
use rune::{Key, Mods};

use super::{Window, scene, texts, with_daemon};
use crate::app::App;
use crate::aside::Beside;
use crate::tabs::Tab;

fn answer(app: &App) -> Option<String> {
    app.aside.chat.answer()
}

#[test]
fn a_question_is_asked_beside_the_conversation() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        window.send("say here");
        window.until(|app| app.thread().is_some() && !app.chat.working() && app.chat.answer().is_some());
        let open = window.rt.state.open.unwrap();
        window.send("/side say there");
        window.until(|app| answer(app).as_deref() == Some("there"));
        window.settle();
        let side = window.rt.state.aside().unwrap().clone();
        assert_eq!((side.side, window.rt.state.open), (Some(open), Some(open)));
        assert_eq!(window.rt.state.draft().text, "");
        // The conversation stays as it is, and the tab only shows what was said in it.
        assert_eq!(window.rt.state.chat.answer().as_deref(), Some("here"));
        let asked = |it: &&crucible_proto::Item| matches!(it.kind, ItemKind::User { .. });
        assert_eq!(window.rt.state.aside.chat.items().iter().filter(asked).count(), 1);
        assert!(window.shows(texts().context_from));
        let listed = crate::overview::listed(&window.rt.state).iter().any(|it| it.id == side.id);
        assert!(!listed, "it belongs to its thread");

        // It goes on in its own field, to which the keyboard already went.
        window.press(Key::Text("from".into()));
        window.press(Key::Enter);
        window.until(|app| answer(app).as_deref() == Some("after say here") && !app.aside.chat.working());
        window.settle();
        window.rt.update(|app, _| app.close_tabs(vec![Tab::Thread(side.id)]));
        window.settle();
        assert!(window.rt.state.state.threads.contains_key(&side.id), "something was said in it");
        assert!(window.rt.state.panel.at(Tab::Thread(side.id)).is_none());

        // What is sent while the agent works waits there, and can be changed in that field.
        window.rt.update(|app, _| app.open_aside(side.id, Mods::default()));
        window.until(|app| answer(app).is_some());
        window.settle();
        for text in ["wait", "say later"] {
            window.press(Key::Text(text.into()));
            window.press(Key::Enter);
            window.until(|app| app.aside.chat.working());
        }
        window.until(|app| app.aside().is_some_and(|it| it.queue.len() == 1));
        window.settle();
        let queued = window.rt.state.aside().unwrap().queue[0].turn;
        window.click(&format!("/queue/{queued}/actions/edit"));
        window.settle();
        assert_eq!(window.rt.state.drafts[&Some(side.id)].text, "say later");
        assert_eq!(window.rt.state.draft().text, "");
        window.press(Key::Text(" on".into()));
        window.press(Key::Enter);
        window.until(|app| app.aside().is_some_and(|it| it.queue[0].text == "say later on"));
        assert_eq!(window.rt.state.drafts[&Some(side.id)].text, "");
        window.rt.update(|app, _| app.stop_thread(side.id));
        window.until(|app| !app.aside.chat.working());

        // One in which nothing was said goes with its tab.
        window.rt.update(|app, _| app.ask_aside(""));
        window.until(|app| app.aside().is_some_and(|it| it.id != side.id));
        let empty = window.rt.state.aside().unwrap().id;
        window.settle();
        window.click("/aside/head/close");
        window.until(|app| !app.state.threads.contains_key(&empty));
    });
}

#[test]
fn two_side_chats_begun_at_once_are_both_asked() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        window.send("say here");
        window.until(|app| app.thread().is_some() && !app.chat.working() && app.chat.answer().is_some());
        window.rt.update(|app, _| {
            app.ask_aside("say one");
            app.ask_aside("say two");
        });
        window.until(|app| {
            let asked = app.state.threads.values().filter(|it| it.side.is_some() && !it.title.is_empty());
            asked.count() == 2
        });
    });
}

#[test]
fn a_subagent_opens_where_the_settings_say() {
    let task = |app: &App| app.tasks.iter().find(|it| Some(*it.1) == app.open).map(|it| *it.0).unwrap();
    for (beside, primary, in_panel) in [
        (Beside::Panel, false, true),
        (Beside::Panel, true, false),
        (Beside::Main, false, false),
        (Beside::Main, true, true),
    ] {
        let mut window = Window::new(|app| *app = scene("info-tasks"));
        window.settle();
        let (open, child) = (window.rt.state.open, task(&window.rt.state));
        window.rt.update(|app, _| {
            app.settings.beside = beside;
            app.open_aside(child, Mods { cmd: primary, ctrl: primary, ..Mods::default() });
        });
        window.settle();
        let app = &window.rt.state;
        if in_panel {
            assert_eq!((app.open, app.aside().map(|it| it.id)), (open, Some(child)));
            assert!(window.shows(texts().subagent_of));
        } else {
            assert_eq!(app.open, Some(child));
        }
    }
}

#[test]
fn the_tab_beside_is_read_again_after_a_lost_connection() {
    let mut window = Window::new(|app| *app = scene("harbor-side-asked"));
    window.settle();
    window.rt.update(|app, _| {
        let side = app.aside().unwrap().id;
        assert!(!app.aside_waits_for(side, true));
        // Nothing was missed, so what is there stays.
        app.resumed(None);
        assert!(!app.aside_waits_for(side, true));
        app.refreshed(Some(&"anna@server".into()));
        assert!(!app.aside_waits_for(side, true));
        app.refreshed(None);
        assert!(app.aside_waits_for(side, true));
    });
}

#[test]
fn the_tab_of_a_removed_side_chat_goes() {
    let mut window = Window::new(|app| *app = scene("harbor-side-asked"));
    window.settle();
    let side = window.rt.state.aside().unwrap().id;
    let gone = crucible_proto::Event::ThreadRemoved(side);
    window.rt.update(|app, _| app.hear(crucible_client::Update::Event { seq: 10, event: gone }.into()));
    window.settle();
    assert!(window.rt.state.aside().is_none() && window.rt.state.panel.at(Tab::Thread(side)).is_none());
}

#[test]
fn a_side_chat_is_named_in_the_message_for_the_thread_beside() {
    let mut window = Window::new(|app| *app = scene("harbor-side-asked"));
    window.settle();
    let side = window.rt.state.aside().unwrap().id;
    window.click("/aside/head/add");
    window.settle();
    let written = window.rt.state.written_text();
    let found = crucible_proto::threads_in(&written);
    assert_eq!(found.iter().map(|it| it.1.thread).collect::<Vec<_>>(), [side], "{written}");

    // One in which nothing was said has no name yet.
    let mut window = Window::new(|app| *app = scene("harbor-side"));
    window.settle();
    window.click("/aside/head/add");
    window.settle();
    assert_eq!(window.rt.state.written_text(), "");
}
