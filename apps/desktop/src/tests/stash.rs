//! Drafts that are put aside and taken up again.

use rune::Key;

use super::{Window, scene, texts};
use crate::attach::plain;

fn written(window: &Window) -> String {
    window.rt.state.written_text()
}

fn writes(window: &mut Window, text: &str) {
    window.press(Key::Text(text.into()));
}

fn begin() -> Window {
    let mut window = Window::new(|app| *app = scene("harbor"));
    window.settle();
    window.rt.update(|app, tx| app.write(tx));
    window.settle();
    window
}

#[test]
fn a_draft_is_put_aside_and_comes_back_elsewhere() {
    let mut window = begin();
    let file = plain(std::path::Path::new("docs/plan.pdf"));
    writes(&mut window, "Add a test");
    window.rt.state.add(window.rt.state.open, file.clone());
    window.command('s');
    window.settle();
    assert_eq!((written(&window).as_str(), window.rt.state.attached().len()), ("", 0));
    assert_eq!(window.rt.state.stash.kept.len(), 1);

    // In another thread the only one comes back at once, below what is written there after all.
    window.rt.update(|app, tx| {
        app.new_thread(None);
        app.write(tx);
    });
    window.settle();
    window.command('s');
    window.settle();
    assert_eq!(written(&window), "Add a test");
    assert_eq!(window.rt.state.attached(), [file]);
    assert!(window.rt.state.stash.kept.is_empty());
}

#[test]
fn the_list_of_what_was_put_aside_is_used_by_keys() {
    let mut window = begin();
    for text in ["one", "two", "three"] {
        writes(&mut window, text);
        window.command('s');
    }
    window.command('s');
    window.settle();
    assert!(window.rt.state.stash_open() && window.shows("three") && window.shows("one"));
    let labelled = |window: &Window, label: &str| {
        window.rt.elements().iter().any(|it| !it.exiting && it.label.as_deref() == Some(label))
    };
    assert!(labelled(&window, texts().close_stash));

    // The latest comes first, and from there on the list is a ring.
    window.press(Key::Up);
    let mods = rune::Mods { cmd: true, ctrl: true, ..Default::default() };
    window.rt.key(rune::KeyEvent { mods, key: Key::Backspace });
    window.settle();
    let kept =
        |window: &Window| window.rt.state.stash.kept.iter().map(|it| it.text.clone()).collect::<Vec<_>>();
    assert_eq!(kept(&window), ["three", "two"]);
    window.press(Key::Enter);
    window.settle();
    assert_eq!((written(&window).as_str(), kept(&window)), ("two", vec!["three".to_owned()]));
    assert!(!window.rt.state.stash_open());

    // Escape closes only the list, and so does writing.
    window.click_text(texts().stash);
    window.settle();
    assert!(window.rt.state.stash_open());
    window.press(Key::Escape);
    assert!(!window.rt.state.stash_open());
    window.click_text(texts().stash);
    writes(&mut window, "!");
    window.settle();
    assert!(!window.rt.state.stash_open());
    // A draft that comes back does not replace what is written.
    window.rt.update(|app, tx| app.unstash(0, tx));
    assert_eq!(written(&window), "two!\n\nthree");
}

#[test]
fn what_was_put_aside_is_still_there_after_a_restart() {
    let folder = tempfile::tempdir().unwrap();
    let mut first = scene("harbor");
    first.remember(folder.path()).unwrap();
    first.rewrite("  indented");
    first.stash_draft(&mut rune::Tx::default());
    first.save();
    let mut second = scene("harbor");
    second.remember(folder.path()).unwrap();
    assert_eq!(second.stash.kept, first.stash.kept);
    assert_eq!(second.stash.kept[0].text, "  indented");
}
