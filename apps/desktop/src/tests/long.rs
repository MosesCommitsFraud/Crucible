//! Long messages in the timeline, and what the buttons of the field say.

use rune::Mods;

use super::{Window, scene, texts, with_daemon};
use crate::sending::Follows;

fn high(window: &Window, end: &str) -> Option<f32> {
    window.rt.elements().iter().rfind(|it| it.path.ends_with(end)).map(|it| it.rect[3])
}

#[test]
fn a_long_message_is_folded_until_it_is_wanted() {
    let mut window = Window::new(|app| *app = scene("harbor-long"));
    window.settle();
    let bubble = high(&window, "/#0/bubble").expect("it is shown");
    assert!((200.0..260.0).contains(&bubble), "{bubble}");
    assert!(window.shows(texts().show_whole_message));
    window.click("/whole");
    window.settle();
    assert!(high(&window, "/#0/bubble").is_some_and(|it| it > 2.0 * bubble));
    assert!(window.shows(texts().show_less));
}

#[test]
fn a_short_message_is_not_folded() {
    let mut window = Window::new(|app| *app = scene("harbor-steered"));
    window.settle();
    assert!(high(&window, "/#0/bubble").is_some() && high(&window, "/whole").is_none());
}

#[test]
fn a_press_with_the_control_key_sends_the_other_way() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        window.send("wait");
        window.until(|app| app.chat.working());
        window.rt.update(|app, _| {
            app.accounts.iter_mut().for_each(|it| it.capabilities.steer = true);
            app.settings.follows = Follows::Steer;
            app.rewrite("say later");
        });
        window.settle();
        let control = if cfg!(target_os = "macos") { Mods::CMD } else { Mods::CTRL };
        window.click_holding("/controls/send", control);
        window.until(|app| app.thread().is_some_and(|it| it.queue.len() == 1));
        assert!(window.rt.state.draft().text.is_empty());
        window.rt.update(|app, _| app.stop());
        window.until(|app| !app.chat.working());
    });
}
