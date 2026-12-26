//! What is mentioned in a message, and its menu.

use super::*;

/// An answer that is nothing but a link, with its menu open.
fn menu_of(said: &str) -> Window {
    let mut window = Window::new(|app| {
        *app = scene("harbor-pictured");
        let thread = app.open.expect("one is open");
        let mut items = app.chat.items().to_vec();
        let last = items.iter_mut().rev().find_map(|it| match &mut it.kind {
            ItemKind::Text { text } => Some(text),
            _ => None,
        });
        *last.expect("something was answered") = said.into();
        let turns = app.chat.turns().to_vec();
        app.chat.show(thread, Conversation { seq: 0, turns, items, ..Conversation::default() });
    });
    window.settle();
    let name = |it: &ElementInfo| it.text.as_deref().is_some_and(|it| it.contains("the one"));
    let [x, y, _, high] = window.rect("the link", name);
    window.rt.secondary_down(x + 30.0, y + high / 2.0);
    window.rt.secondary_up(x + 30.0, y + high / 2.0);
    window.settle();
    window
}

fn entries(window: &Window) -> Vec<String> {
    let entries = window.rt.elements();
    let entries = entries.iter().filter(|it| it.role.starts_with("menuitem"));
    entries.filter_map(|it| it.label.as_deref().map(str::to_owned)).collect()
}

#[test]
fn a_file_in_an_answer_has_a_menu() {
    let mut window = menu_of("[the one](src/checkout/total.ts:12)");
    let t = texts();
    let all = [t.open_in_editor, t.show_in_folder, t.copy_relative_path, t.copy_whole_path];
    assert_eq!(entries(&window), all);
    let clipboard = rune::clipboard::memory();
    window.rt.use_clipboard(&clipboard);
    window.click_entry(t.copy_relative_path);
    let short = Path::new("src").join("checkout").join("total.ts:12");
    assert_eq!(clipboard.text().map(|it| it.to_string()), Some(short.to_string_lossy().into_owned()));
    assert!(window.rt.state.link_menu.is_none());

    assert!(entries(&menu_of("[the one](out/report.html)")).contains(&t.open_in_own_browser.to_owned()));
    let mut window = menu_of("[the one](out/shot.png)");
    window.click_entry(t.preview_media);
    assert!(window.rt.state.enlarged.is_some());
}

#[test]
fn an_address_in_an_answer_has_a_menu() {
    let window = menu_of("[the one](https://example.com/a)");
    let t = texts();
    assert_eq!(entries(&window), [t.open_in_own_browser, t.browser_outside, t.copy_link]);
}
