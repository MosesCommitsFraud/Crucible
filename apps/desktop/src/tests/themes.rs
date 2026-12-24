//! Choosing themes and making one's own.

use crucible_theme::{Named, Role, Theme, Tone};
use rune::{Key, KeyEvent};

use super::{Window, scene, texts};
use crate::app::App;

use crate::memory::Kept;
use crate::settings::{Brightness, Page, Settings};
use crate::themes::{Adding, Choice, both};

const CRUCIBLE: Choice = Choice::Named(Named::Crucible);

#[test]
fn a_theme_of_ones_own_is_made_shared_and_kept() {
    let folder = tempfile::tempdir().unwrap();
    let mut window = Window::sized((1200.0, 1200.0), |app| {
        *app = scene("settings");
        app.remember(folder.path()).unwrap();
        app.settings.theme = both(Named::Grove);
        app.page = Some(Page::Appearance);
    });
    window.click("/buttons/create");
    window.settle();
    window.rt.key(KeyEvent::from(Key::Text("Moos".into())));
    window.settle();
    window.click("/theme-editor/inside/foot/save");
    window.settle();
    assert_eq!(*window.rt.state.settings.theme.of(true), Choice::Own(1));
    assert_eq!(window.rt.state.colors(true), *Named::Grove.colors(true));
    assert!(window.shows("Moos"));
    let file = folder.path().join("moos.json");
    window.rt.state.export_theme(1, &file, texts());
    let written = std::fs::read_to_string(&file).unwrap();
    assert!(written.contains("\"sidebar\": \"#0c0f0d\"") && !written.contains("\"number\""), "{written}");

    // The same file can be added beside it.
    window.rt.update(move |app, _| {
        app.themes.adding = Some(Adding::of(&written));
        app.take_theme(texts());
    });
    window.settle();
    window.click("/twins/buttons/both");
    window.settle();
    window.click("/2/foot");
    assert_eq!(*window.rt.state.settings.theme.of(true), Choice::Own(2));
    assert_eq!(window.rt.state.colors(true), *Named::Grove.colors(true));
    window.rt.state.save();

    let mut next = App::new();
    next.remember(folder.path()).unwrap();
    assert_eq!(next.colors(true), *Named::Grove.colors(true));
    assert_eq!(next.themes.own.len(), 2);
    assert_eq!(next.themes.own[1].theme.name, "Moos (1)");

    window.click("/2/foot/acts/remove");
    window.settle();
    window.click("/buttons/act");
    assert_eq!(*window.rt.state.settings.theme.of(true), Choice::Named(Named::Crucible));
    assert_eq!(window.rt.state.themes.own.len(), 1);
}

#[test]
fn light_and_dark_have_themes_of_their_own() {
    let mut window = Window::sized((1700.0, 2600.0), |app| *app = scene("settings"));
    window.click("/pictures/row-1/Iris/foot");
    window.settle();
    let theme = window.rt.state.settings.theme;
    assert_eq!((theme.light, theme.dark), (CRUCIBLE, Choice::Named(Named::Iris)));
    let chosen = |window: &Window| -> Vec<String> {
        let all = window.rt.elements().into_iter();
        let signs = all.filter(|it| it.path.contains("/cards/") && it.path.ends_with("/badge"));
        signs.filter_map(|it| Some(it.path.rsplit('/').nth(3)?.to_owned())).collect()
    };
    // A window that follows the system has both in use, and a sign says which is for what.
    assert_eq!(chosen(&window), ["Light", "Iris"]);
    assert_eq!(window.rt.state.settings.brightness, Brightness::System);

    // One that is always light turns dark for a theme that is only for the dark, and back.
    window.click("/scheme/light");
    window.settle();
    assert_eq!(chosen(&window), ["Light"]);
    window.click("/pictures/row-1/Rose/foot");
    window.settle();
    assert_eq!(window.rt.state.settings.brightness, Brightness::Dark);
    assert_eq!(chosen(&window), ["Rose"]);
    window.click("/base/row-0/Light/foot");
    window.settle();
    assert_eq!(window.rt.state.settings.brightness, Brightness::Light);
    assert_eq!(*window.rt.state.settings.theme.of(true), Choice::Named(Named::Rose));
    window.click("/base/row-0/Dark/foot");
    window.settle();
    assert_eq!(chosen(&window), ["Dark"]);
    assert_eq!(window.rt.state.settings.theme, both(Named::Crucible));

    // A copy says whose it is, and can be changed before it is kept.
    window.click("/pictures/row-1/Ember/foot/acts/copy");
    window.settle();
    let copy = window.rt.state.themes.draft.as_ref().unwrap();
    assert_eq!(copy.name.text, texts().copy_of.replace("{}", "Ember"));
    assert_eq!(copy.colors.dark, *Named::Ember.colors(true));
}

#[test]
fn contrast_and_glass_change_the_window_at_once() {
    let mut window = Window::sized((1200.0, 2000.0), |app| *app = scene("settings"));
    let colors = |window: &Window| {
        let app = &window.rt.state;
        let theme = Theme::new(&app.tokens(true), true, app.settings.wishes());
        (theme.t.muted_foreground, theme.kit.metrics.popup_backdrop)
    };
    let before = colors(&window);
    // They are further down on the page.
    window.rt.update(|_, tx| tx.scroll_into_view("glass"));
    window.settle();
    let slide = |window: &mut Window, line: &str| {
        let [x, y, wide, high] =
            window.rect(line, |it| it.path.ends_with(&format!("/{line}/control/slider")));
        window.press_at(x + wide - 1.0, y + high / 2.0);
    };
    slide(&mut window, "contrast");
    slide(&mut window, "glass");
    let settings = window.rt.state.settings;
    assert_eq!((settings.contrast, settings.glass), (200, 100));
    let after = colors(&window);
    assert!(before.0 != after.0 && before.1 != after.1, "{before:?} {after:?}");
    window.click("/contrast/about/named/reset");
    assert_eq!(window.rt.state.settings.contrast, 100);
}

#[test]
fn fonts_are_set_one_by_one_where_the_user_wants_it() {
    let mut window = Window::sized((1280.0, 3000.0), |app| *app = scene("settings"));
    let has = |window: &Window, line: &str| {
        window.rt.elements().iter().any(|it| it.path.ends_with(&format!("/type/rows/{line}")))
    };
    assert!(has(&window, "code-font") && !has(&window, "terminal-font") && !has(&window, "more/apart"));
    window.click("/type/rows/more/head");
    window.click("/apart/choice");
    window.settle();
    assert!(has(&window, "prompt-font") && has(&window, "terminal-font"));
    // The least is 8 points.
    window.choose("terminal-size", 1);
    window.choose("code-size", 5);
    let fonts = |window: &Window| window.rt.state.settings.wishes().fonts;
    assert_eq!((fonts(&window).terminal.size, fonts(&window).code.size), (9.0, 15.0));
    window.click("/terminal-font/line/about/named/reset");
    assert_eq!((fonts(&window).terminal.size, fonts(&window).code.size), (12.0, 15.0));
    window.click("/apart/choice");
    assert_eq!(fonts(&window).terminal.size, 15.0);

    // The samples follow, and so does what is open already.
    window.click("/wrap/choice");
    assert!(!window.rt.state.settings.wrap && !window.rt.state.review.wraps());
    window.rt.state.review.clear();
    assert!(!window.rt.state.review.wraps());
}

/// What an earlier version has kept: one theme for both, a theme that is gone since, and themes of eight colours.
#[test]
fn what_an_earlier_version_kept_is_still_read() {
    let settings = |theme: &str| -> Settings {
        serde_json::from_str(&format!(r#"{{"theme": {theme}, "size": 110}}"#)).unwrap()
    };
    for (theme, want) in [
        (r#""grove""#, both(Named::Grove)),
        (r#""ocean""#, both(Named::Carina)),
        (r#""orchid""#, both(Named::Rose)),
        (r#""monochrome""#, both(Named::Crucible)),
        (r#""some_later_one""#, both(Named::Crucible)),
    ] {
        let read = settings(theme);
        assert_eq!((read.theme, read.size), (want, 110));
    }
    let halves = settings(r#"{"dark": "iris", "light": 7}"#).theme;
    assert_eq!((halves.dark, halves.light), (Choice::Named(Named::Iris), Choice::Own(7)));
    assert_eq!(settings(&serde_json::to_string(&halves).unwrap()).theme, halves);

    let eight = r##"{"frame": "#21362b", "card": "#1b2821", "text": "#fffaff", "muted": "#a7a9aa",
        "frame_muted": "#bdbdbf", "line": "#415f4f", "primary": "#69d69a", "on_primary": "#241523"}"##;
    let kept = format!(
        r##"{{"draft": "Hallo", "settings": {{"theme": 3}}, "themes": [
            {{"id": 3, "version": 1, "name": "Moos", "dark": {eight}, "light": {eight}}},
            {{"version": 9, "name": "Later"}}]}}"##
    );
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("window.json"), kept).unwrap();
    let mut app = App::new();
    app.remember(folder.path()).unwrap();
    let canvas = "#1b2821".parse::<Tone>().unwrap();
    assert_eq!([true, false].map(|dark| app.colors(dark).get(Role::Canvas)), [canvas, canvas]);
    assert_eq!(app.themes.own[0].theme.name, "Moos");
    // What only a later version knows is not lost.
    app.settings.size = 110;
    app.save();
    let written = std::fs::read(folder.path().join("window.json")).unwrap();
    let again: Kept = serde_json::from_slice(&written).unwrap();
    assert_eq!((again.themes.len(), again.unsent[0].text.as_str()), (2, "Hallo"));
    assert_eq!(again.themes[1]["name"], "Later");
}
