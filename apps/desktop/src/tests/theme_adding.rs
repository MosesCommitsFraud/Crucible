//! Taking up themes from files and from pasted text.

use std::path::PathBuf;

use crucible_theme::Named;
use rune::{Key, KeyEvent};

use super::{Window, scene, texts};
use crate::settings::Page;
use crate::themes::{Choice, both};

fn dialog() -> Window {
    let mut window = Window::sized((1280.0, 1000.0), |app| {
        *app = scene("settings");
        app.page = Some(Page::Appearance);
    });
    window.click("/buttons/add");
    window.settle();
    window
}

fn open(window: &Window) -> bool {
    window.rt.state.themes.adding.is_some()
}

fn names(window: &Window) -> Vec<&str> {
    window.rt.state.themes.own.iter().map(|it| it.theme.name.as_str()).collect()
}

fn ours(name: &str, canvas: &str) -> String {
    format!(r#"{{"version": 1, "name": "{name}", "appearance": "dark", "colors": {{"canvas": "{canvas}"}}}}"#)
}

fn theirs(name: &str, ground: &str) -> String {
    format!(r#"{{"name": "{name}", /* of an editor */ "colors": {{"editor.background": "{ground}",}}}}"#)
}

fn write(window: &mut Window, words: &str) {
    window.click("/files/text/json");
    window.command('a');
    window.rt.key(KeyEvent::from(Key::Text(words.into())));
    window.settle();
}

/// Lets go of files above the place for them.
fn drop_on_it(window: &mut Window, files: Vec<PathBuf>) {
    let [x, y, _, _] = window.rect("the place", |it| it.path.ends_with("/files/place"));
    let over = Some((x + 20.0, y + 20.0));
    window.rt.drag_files(files.clone(), over);
    window.settle();
    window.rt.drop_files(files, over);
    window.settle();
}

#[test]
fn a_pasted_theme_is_in_use_at_once() {
    let mut window = dialog();
    window.click("/files/buttons/add");
    assert!(open(&window), "there is nothing to add yet");
    write(&mut window, "{\"version\": 1}");
    window.click("/files/buttons/add");
    window.settle();
    assert!(window.shows(texts().theme_without_name) && names(&window).is_empty());

    write(&mut window, &theirs("quiet-dark", "#101418"));
    assert!(!window.shows(texts().theme_without_name), "it is another text now");
    window.click("/files/buttons/add");
    window.settle();
    assert!(!open(&window) && names(&window) == ["Quiet Dark"]);
    assert!(window.shows(&texts().theme_added.replacen("{}", "Quiet Dark", 1)));
    assert!(window.shows(texts().theme_is_dark));
    // It has no light version, so that stays as it was.
    let theme = window.rt.state.settings.theme;
    assert_eq!((theme.dark, theme.light), (Choice::Own(1), Choice::Named(Named::Crucible)));
}

#[test]
fn a_theme_that_is_there_is_replaced_or_stays() {
    let mut window = dialog();
    write(&mut window, &ours("Moos", "#101418"));
    window.click("/files/buttons/add");
    window.settle();
    let mut again = |canvas: &str, press: &str| {
        window.click("/buttons/add");
        window.settle();
        write(&mut window, &ours("Moos", canvas));
        window.click("/files/buttons/add");
        window.settle();
        assert!(window.shows(texts().already_installed));
        window.click(&format!("/twins/buttons/{press}"));
        window.settle();
        let ground = window.rt.state.seen(true).0.background;
        let known = names(&window).into_iter().map(str::to_owned).collect::<Vec<_>>();
        let was_open = open(&window);
        if was_open {
            window.press(Key::Escape);
            window.settle();
        }
        (known, crucible_theme::Tone::of(ground).to_string(), was_open)
    };
    let moos =
        |more: &[&str]| std::iter::once("Moos").chain(more.iter().copied()).map(str::to_owned).collect();
    assert_eq!(again("#201418", "back"), (moos(&[]), "#101418".into(), true));
    assert_eq!(again("#201418", "cancel"), (moos(&[]), "#101418".into(), false));
    assert_eq!(again("#201418", "update"), (moos(&[]), "#201418".into(), false));
    assert_eq!(again("#301418", "both"), (moos(&["Moos (1)"]), "#201418".into(), false));
}

#[test]
fn files_are_dropped_on_the_dialog() {
    let folder = tempfile::tempdir().unwrap();
    let file = |name: &str, content: String| {
        let path = folder.path().join(name);
        std::fs::write(&path, content).unwrap();
        path
    };
    let light = file("a.json", theirs("Github Light", "#fafafa"));
    let dark = file("b.json", theirs("Github Dark", "#101418"));
    let large = file("c.json", " ".repeat(300 * 1024));
    let mut window = dialog();
    // A single one can be looked at first.
    drop_on_it(&mut window, vec![dark.clone()]);
    assert!(window.shows("b.json") && names(&window).is_empty());
    drop_on_it(&mut window, vec![large.clone()]);
    assert!(window.shows("300 KB") && window.shows("b.json"));

    drop_on_it(&mut window, vec![dark.clone(), light.clone(), large]);
    assert!(window.shows("c.json: "), "what could not be read is said");
    assert_eq!(names(&window), ["Github"]);
    let both_versions = &window.rt.state.themes.own[0].theme;
    assert!(both_versions.half(true).is_some() && both_versions.half(false).is_some());
    assert_eq!(window.rt.state.settings.theme, both(Named::Crucible), "several are not chosen");

    drop_on_it(&mut window, vec![dark, light]);
    assert!(window.shows(texts().already_installed));
    window.click("/twins/buttons/both");
    window.settle();
    assert!(!open(&window) && names(&window) == ["Github", "Github (1)"]);
}
