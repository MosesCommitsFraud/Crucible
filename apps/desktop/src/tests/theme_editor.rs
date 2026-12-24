//! Making and changing a theme, with the window as what is seen of it.

use crucible_theme::{Named, Role, Tone};
use rune::{Key, KeyEvent};

use super::{Window, scene, texts};
use crate::app::App;
use crate::settings::Page;
use crate::themes::{Choice, both};

fn page() -> Window {
    Window::sized((1100.0, 1000.0), |app| {
        *app = scene("settings");
        app.page = Some(Page::Appearance);
    })
}

fn write(window: &mut Window, words: &str) {
    window.rt.key(KeyEvent::from(Key::Text(words.into())));
    window.settle();
}

fn open(window: &Window) -> bool {
    window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with("/theme-editor/inside"))
}

/// The colour the window is drawn with.
fn canvas(app: &App) -> Tone {
    Tone::of(app.seen(true).0.background)
}

fn tone(code: &str) -> Tone {
    code.parse().unwrap()
}

#[test]
fn a_new_theme_is_seen_at_once_and_kept_when_it_is_saved() {
    let mut window = page();
    let before = canvas(&window.rt.state);
    window.click("/buttons/create");
    window.settle();
    // The keyboard is where its name goes.
    write(&mut window, "Moos");
    window.click("/canvas/code");
    window.command('a');
    write(&mut window, "#1b2821");
    assert_eq!(canvas(&window.rt.state), tone("#1b2821"));
    assert!(window.rt.state.themes.own.is_empty(), "nothing is kept yet");
    // Everything else follows from the two colours.
    let raised = |app: &App| Tone::of(app.seen(true).0.popover);
    assert_ne!(raised(&window.rt.state), tone("#111111"));

    window.click("/theme-editor/inside/foot/cancel");
    assert!(!open(&window) && window.rt.state.page.is_some());
    assert_eq!(canvas(&window.rt.state), before);

    window.click("/buttons/create");
    window.settle();
    write(&mut window, "Moos");
    window.click("/theme-editor/inside/foot/save");
    window.settle();
    assert!(!open(&window));
    let app = &window.rt.state;
    let [own] = &app.themes.own[..] else { panic!("one theme") };
    assert_eq!((own.theme.name.as_str(), own.theme.managed), ("Moos", true));
    assert_eq!(app.settings.theme.dark, Choice::Own(own.id));
    // It has the version that was worked on. The other one keeps its theme.
    assert!(own.theme.half(true).is_some() && own.theme.half(false).is_none());
    assert_eq!(app.settings.theme.light, Choice::Named(Named::Crucible));
}

#[test]
fn a_theme_of_the_same_name_gets_the_version_it_lacks() {
    let mut window = page();
    for _ in 0..2 {
        window.click("/buttons/create");
        window.settle();
        write(&mut window, "Moos");
        if !window.rt.state.themes.own.is_empty() {
            // Its dark version is there, so that the light one is worked on.
            assert!(window.shows(texts().add_light));
            window.click("/versions/dark");
            window.settle();
            assert!(window.shows(texts().add_light), "the dark one stays closed");
        }
        window.click("/theme-editor/inside/foot/save");
        window.settle();
    }
    let app = &window.rt.state;
    assert_eq!(app.themes.own.len(), 1);
    let own = app.themes.own[0].id;
    assert!([true, false].iter().all(|dark| app.themes.own[0].theme.half(*dark).is_some()));
    assert_eq!((app.settings.theme.dark, app.settings.theme.light), (Choice::Own(own), Choice::Own(own)));

    // Nothing is left for a third.
    window.click("/buttons/create");
    window.settle();
    write(&mut window, "moos ");
    window.click("/theme-editor/inside/foot/save");
    window.settle();
    let both = texts().has_both.replace("{}", "Moos");
    assert!(window.shows(&texts().pick_other_name.replace("{}", &both)));
    assert_eq!(window.rt.state.themes.own.len(), 1);
}

#[test]
fn a_theme_is_changed_in_the_versions_it_has() {
    let mut window = page();
    window.rt.update(|app, _| {
        app.copy_theme(Choice::Named(Named::Iris), true, texts());
        app.save_draft(texts());
        app.settings.theme = both(Named::Grove);
    });
    window.settle();
    window.click("/1/foot/acts/edit");
    window.settle();
    // It is seen while it is worked on, though another one is in use.
    assert_eq!(canvas(&window.rt.state), Named::Iris.colors(true).get(Role::Canvas));
    window.click("/versions/light");
    window.settle();
    assert!(window.rt.state.seen(true).1, "there is no light version");

    // A single colour takes those along that belong to it.
    window.rt.update(|app, _| {
        *app.typed_color(Role::Border) = rune::TextEdit::new("#123456");
        app.take_color(Role::Border, false);
    });
    let colors = |app: &App| *app.themes.draft.as_ref().unwrap().colors.of(true);
    let now = colors(&window.rt.state);
    assert_eq!([Role::Border, Role::SidebarBorder].map(|it| now.get(it)), [tone("#123456"); 2]);
    assert_eq!(now.get(Role::Canvas), Named::Iris.colors(true).get(Role::Canvas));
    window.click("/theme-editor/inside/foot/save");
    window.settle();
    let app = &window.rt.state;
    assert_eq!(app.settings.theme, both(Named::Grove));
    assert_eq!(app.themes.own[0].theme.half(true).unwrap().get(Role::Border), tone("#123456"));
    assert!(!app.themes.own[0].theme.managed);

    // With only the two colours the others follow from them again.
    window.click("/1/foot/acts/edit");
    window.settle();
    window.click("/every/all");
    window.settle();
    assert_ne!(colors(&window.rt.state).get(Role::Border), tone("#123456"));
}

#[test]
fn two_themes_of_one_version_each_become_one() {
    let mut window = page();
    window.rt.update(|app, _| {
        for (name, dark) in [("Moos", true), ("Heide", false), ("Farn", true)] {
            app.new_theme(dark);
            app.themes.draft.as_mut().unwrap().name = rune::TextEdit::new(name);
            app.save_draft(texts());
        }
    });
    window.settle();
    let named = |window: &mut Window, id: u32, name: &'static str| {
        window.rt.update(move |app, _| {
            app.edit_theme(id, true);
            app.themes.draft.as_mut().unwrap().name = rune::TextEdit::new(name);
        });
        window.settle();
        assert!(window.shows(&texts().merge_into_theme.replace("{}", "Moos")));
        window.click("/theme-editor/inside/foot/save");
        window.settle();
    };
    // Both have a dark version, and none of them may be lost.
    named(&mut window, 3, "Moos");
    let taken = texts().has_dark.replace("{}", "Moos");
    assert!(window.shows(&texts().pick_other_name.replace("{}", &taken)));
    assert_eq!(window.rt.state.themes.own.len(), 3);
    named(&mut window, 2, "Moos");
    let app = &window.rt.state;
    assert_eq!(app.themes.own.iter().map(|it| it.id).collect::<Vec<_>>(), [1, 3]);
    assert!([true, false].iter().all(|dark| app.themes.own[0].theme.half(*dark).is_some()));
    assert_eq!(app.settings.theme.light, Choice::Own(1));
}

#[test]
fn colours_are_found_by_what_follows_from_them() {
    let mut window = page();
    window.rt.update(|app, _| app.copy_theme(Choice::Named(Named::Carina), true, texts()));
    window.settle();
    let shown = |window: &Window| -> Vec<String> {
        let rows = window
            .rt
            .elements()
            .into_iter()
            .filter(|it| it.path.contains("/theme-editor/") && it.path.ends_with("/code"));
        rows.filter_map(|it| Some(it.path.rsplit('/').nth(1)?.to_owned())).collect()
    };
    assert_eq!(shown(&window).len(), 21);
    window.click("/control/place/filter");
    write(&mut window, "placeholder");
    assert_eq!(shown(&window), ["mutedForeground"]);
    // Escape empties the field before it closes the editor.
    window.press(Key::Escape);
    assert!(open(&window) && shown(&window).len() > 1);
    window.press(Key::Escape);
    window.settle();
    assert!(!open(&window));
    // Only then it means the window below.
    assert_eq!(window.rt.state.page, Some(Page::Appearance));
    window.click("/buttons/create");
    window.settle();
    window.click("/contrast/about");
    window.press(Key::Escape);
    window.settle();
    assert!(open(&window) && window.rt.state.page_list, "from the page to the list of them");
}

#[test]
fn the_picker_changes_a_colour_and_takes_it_back() {
    let mut window = page();
    window.click("/buttons/create");
    window.settle();
    let accent = |window: &Window| window.rt.state.themes.draft.as_ref().unwrap().color(Role::Accent);
    let before = accent(&window);
    window.click("/mix-accent-trigger/dot");
    window.settle();
    window.click("/parts/hue");
    window.settle();
    let mixed = accent(&window);
    assert_ne!(mixed, before);
    window.press(Key::Escape);
    window.settle();
    assert_eq!(accent(&window), before);
    assert!(open(&window));

    window.click("/mix-accent-trigger/dot");
    window.settle();
    window.click("/rgb");
    window.command('a');
    write(&mut window, "rgb(105, 214, 154)");
    // It is moved to where it can be read, and the other field says what was typed.
    let green = accent(&window);
    assert!(green != before && green != mixed);
    let mixing = |window: &Window| {
        let mixing = window.rt.state.themes.draft.as_ref().unwrap().mixing.as_ref();
        mixing.map(|it| (it.hex.text.clone(), it.rgb.text.clone()))
    };
    assert_eq!(mixing(&window), Some(("#69d69a".into(), "rgb(105, 214, 154)".into())));
    window.press(Key::Escape);
    window.settle();
    assert_eq!(accent(&window), before);
    window.click("/mix-accent-trigger/dot");
    window.settle();
    window.click("/parts/hue");
    // A press beside it leaves it as it is.
    let [x, y, _, high] = window.rect("foot", |it| it.path.ends_with("/theme-editor/inside/foot"));
    window.press_at(x + 20.0, y + high / 2.0);
    window.settle();
    assert_eq!(accent(&window), mixed);
    assert!(mixing(&window).is_none());
}

#[test]
fn the_editor_can_be_moved_resized_and_made_small() {
    let mut window = page();
    window.click("/buttons/create");
    window.settle();
    let place = |window: &Window| window.rect("editor", |it| it.path.ends_with("/theme-editor"));
    let [x, y, wide, high] = place(&window);
    assert_eq!((x + wide, y + high), (1100.0 - 16.0, 1000.0 - 16.0));
    let pull = |window: &mut Window, from: (f32, f32), to: (f32, f32)| {
        window.rt.pointer_move(from.0, from.1);
        window.rt.pointer_down(from.0, from.1);
        window.rt.pointer_move(to.0, to.1);
        window.frame();
        window.rt.pointer_up(to.0, to.1);
        window.settle();
    };
    pull(&mut window, (x + 20.0, y + 20.0), (x - 180.0, y - 80.0));
    let moved = place(&window);
    assert_eq!((moved[0], moved[1]), (x - 200.0, y - 100.0));
    // Its head never leaves the window.
    pull(&mut window, (moved[0] + 20.0, moved[1] + 20.0), (-500.0, 5000.0));
    let [left, top, ..] = place(&window);
    assert_eq!((left, top), (8.0, 1000.0 - 48.0));
    pull(&mut window, (left + 20.0, top + 20.0), (220.0, 120.0));

    let [x, y, wide, high] = place(&window);
    pull(&mut window, (x + wide - 4.0, y + high - 4.0), (x + wide + 96.0, y + high + 46.0));
    assert_eq!(place(&window), [x, y, wide + 100.0, high + 50.0]);
    window.click("/head/fold");
    window.settle();
    assert!(place(&window)[3] < 48.0);
    window.click("/head/fold");
    window.settle();
    assert_eq!(place(&window), [x, y, wide + 100.0, high + 50.0]);
}

#[test]
fn the_editor_shows_where_a_colour_is_used() {
    let mut window = page();
    window.rt.update(|app, _| app.copy_theme(Choice::Named(Named::Grove), true, texts()));
    window.settle();
    let frames = |window: &Window| {
        let framed = |it: &&rune::ElementInfo| it.path.contains("/theme-uses/");
        window.rt.elements().iter().filter(framed).map(|it| it.rect).collect::<Vec<_>>()
    };
    assert!(frames(&window).is_empty());
    // It is further down in the editor.
    window.rt.update(|_, tx| tx.scroll_into_view("sidebar/uses"));
    window.settle();
    window.click("/sidebar/uses");
    window.settle();
    window.settle();
    let framed = frames(&window);
    assert!(!framed.is_empty());
    let draft = window.rt.state.themes.draft.as_ref().unwrap();
    assert_eq!((draft.at, draft.inspect.uses()), (Some(Role::Sidebar), framed.len()));
    // The list of threads is one of them, the editor is not.
    assert!(framed.iter().any(|it| it[0] < 10.0 && it[3] > 500.0), "{framed:?}");
    // The frames are only seen: what lies below can be pressed. A second time they are gone.
    window.click("/sidebar/uses");
    window.settle();
    window.settle();
    assert!(frames(&window).is_empty() && window.shows(texts().select_color));
}

#[test]
fn a_colour_is_taken_from_the_window() {
    let mut window = page();
    window.rt.update(|app, _| {
        app.copy_theme(Choice::Named(Named::Crucible), true, texts());
        app.page = None;
    });
    window.settle();
    let at = |window: &Window| window.rt.state.themes.draft.as_ref().unwrap().at;
    window.click("/head/pick");
    window.settle();
    assert!(window.shows(texts().select_element));
    // Escape ends only that.
    window.press(Key::Escape);
    window.settle();
    assert!(open(&window) && !window.shows(texts().select_element));

    window.click("/head/pick");
    window.settle();
    let words = window.rt.elements().into_iter().find(|it| it.path.contains("/sidebar") && it.text.is_some());
    let [x, y, wide, high] = words.unwrap().rect;
    let (x, y) = (x + wide / 2.0, y + high / 2.0);
    window.rt.pointer_move(x, y);
    window.settle();
    assert!(window.rt.elements().iter().any(|it| it.path.contains("/theme-pick-frame")));
    window.rt.pointer_down(x, y);
    window.rt.pointer_up(x, y);
    window.settle();
    assert!(at(&window).is_some() && !window.shows(texts().select_element));
    assert!(open(&window));
}
