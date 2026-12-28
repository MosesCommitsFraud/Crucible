//! Nothing in the list or in the card reaches out of its row, however narrow that is and however long the words are.

use super::*;

/// The narrowest list there can be, the usual one, and a wide one.
const WIDTHS: [f32; 3] = [208.0, 256.0, 480.0];
const CARDS: [&str; 7] = [
    "harbor-details",
    "harbor-details-git",
    "harbor-details-checks",
    "harbor-details-resolve",
    "harbor-details-open",
    "harbor-working",
    "info",
];
const SCENES: [&str; 5] = ["harbor", "harbor-flat", "harbor-failed", "harbor-approval", "two-lines"];

fn window(name: &str, language: Language, wide: f32) -> Window {
    let mut window = Window::sized((1440.0, 1600.0), |app| {
        *app = scene(name);
        app.settings.language = language;
        app.list.edge.wide = Some(wide);
    });
    window.settle();
    window
}

fn right(of: &ElementInfo) -> f32 {
    of.rect[0] + of.rect[2]
}

/// What reaches out of the row at `path`.
fn sticks_out(window: &Window, path: &str) -> Vec<String> {
    let elements = window.rt.elements();
    let row = elements.iter().find(|it| !it.exiting && it.path == path).expect("the row is there");
    let within = |it: &&ElementInfo| {
        // The grips of the card lie on its edge.
        let grip = it.path.contains("/move-");
        !it.exiting
            && !grip
            && it.rect[2] > 0.0
            && it.path.strip_prefix(path).is_some_and(|it| it.starts_with('/'))
    };
    let out = |it: &&ElementInfo| right(it) > right(row) + 0.5 || it.rect[0] < row.rect[0] - 0.5;
    elements.iter().filter(within).filter(out).map(|it| format!("{} {:?}", it.path, it.rect)).collect()
}

/// The rows of all threads and the headings in the list.
fn rows(window: &Window) -> Vec<String> {
    let threads: Vec<String> = window.rt.state.state.threads.keys().map(|it| format!("/{it}")).collect();
    let is_row = |it: &&ElementInfo| {
        let named = it.path.ends_with("/heading") || threads.iter().any(|end| it.path.ends_with(end));
        !it.exiting && it.path.contains("/sidebar") && named && it.rect[2] > 100.0
    };
    window.rt.elements().iter().filter(is_row).map(|it| it.path.to_string()).collect()
}

fn part(window: &Window, title: &str, end: &str) -> Option<ElementInfo> {
    let row = format!("/{}/", titled(&window.rt.state, title).id);
    let here = |it: &ElementInfo| !it.exiting && it.path.contains(&row) && it.path.ends_with(end);
    window.rt.elements().into_iter().find(here)
}

#[test]
fn nothing_in_the_list_reaches_out_of_its_row() {
    for name in SCENES {
        for language in [Language::German, Language::English] {
            for wide in WIDTHS {
                let mut window = window(name, language, wide);
                for project in [None, window.rt.state.project()] {
                    window.rt.update(move |app, _| app.go_in_rail(project));
                    window.settle();
                    let rows = rows(&window);
                    assert!(rows.len() > 3, "{name}: {rows:?}");
                    let out: Vec<String> = rows.iter().flat_map(|it| sticks_out(&window, it)).collect();
                    assert!(out.is_empty(), "{name} {language:?} {wide}: {out:#?}");
                }
            }
        }
    }
}

#[test]
fn rows_that_the_user_arranged_keep_within_their_edges_too() {
    // Beside the short name of a project there is room for the English word even in the narrowest list.
    for (language, wide, said) in [
        (Language::German, WIDTHS[0], false),
        (Language::German, WIDTHS[2], true),
        (Language::English, WIDTHS[0], true),
        (Language::English, WIDTHS[2], true),
    ] {
        let mut window = window("harbor-flat", language, wide);
        window.rt.update(|app, _| app.list.layout.add_spacer());
        window.settle();
        let out: Vec<String> = rows(&window).iter().flat_map(|it| sticks_out(&window, it)).collect();
        assert!(out.is_empty(), "{language:?} {wide}: {out:#?}");
        assert!(part(&window, "Upgrade to Node", "/state/glyph").is_some());
        assert_eq!(part(&window, "Upgrade to Node", "/state/word").is_some(), said, "{language:?} {wide}");
    }
}

#[test]
fn a_state_has_its_word_only_where_the_title_keeps_its_room() {
    for (language, texts) in
        [(Language::German, &crucible_kit::GERMAN), (Language::English, &crucible_kit::ENGLISH)]
    {
        for (wide, said) in [(208.0, false), (480.0, true)] {
            let window = window("harbor-failed", language, wide);
            let failed = window.rt.state.thread().unwrap().title.clone();
            let label = format!("{failed}, {}", texts.status_failed);
            assert!(window.names(&label), "a screen reader hears it in any case");
            assert!(part(&window, &failed, "/state/glyph").is_some());
            let word = part(&window, &failed, "/state/word").and_then(|it| it.text);
            assert_eq!(word.as_deref(), said.then_some(texts.status_failed), "{language:?} {wide}");
            let title = part(&window, &failed, "/title").unwrap().rect;
            assert!(title[2] >= 96.0, "{language:?} {wide}: {title:?}");
        }
    }
}

#[test]
fn nothing_in_the_card_reaches_out_of_it() {
    for name in CARDS {
        for language in [Language::German, Language::English] {
            let window = window(name, language, 256.0);
            let elements = window.rt.elements();
            let card = elements.iter().find(|it| !it.exiting && it.path.ends_with("/info-side/info"));
            let out = sticks_out(&window, &card.expect("there is room for it").path);
            assert!(out.is_empty(), "{name} {language:?}: {out:#?}");
            // Whatever does not fill a line ends before its edge.
            let card = window.rect("the card", |it| it.path.ends_with("/info-side/info"));
            let end = card[0] + card[2] - 8.0;
            let out: Vec<_> = window
                .rt
                .elements()
                .into_iter()
                .filter(|it| {
                    let within = it.path.contains("/info-side/info/") && !it.path.contains("/move-");
                    within && !it.exiting && it.rect[0] > card[0] + 10.0 && right(it) > end + 0.5
                })
                .map(|it| format!("{} {:?}", it.path, it.rect))
                .collect();
            assert!(out.is_empty(), "{name} {language:?}: {out:#?}");
        }
    }
}

#[test]
fn nobody_at_a_comment_is_hidden_by_the_buttons_beside_them() {
    for wide in [1024.0, 1280.0] {
        let mut window = Window::sized((wide, 1600.0), |app| *app = scene("harbor-pull"));
        window.settle();
        let elements = window.rt.elements();
        let is = |it: &&ElementInfo, end: &str| {
            !it.exiting && it.path.contains("/card-") && it.path.ends_with(&format!("/head/{end}"))
        };
        let heads: Vec<_> = elements.iter().filter(|it| is(it, "identity")).collect();
        assert!(!heads.is_empty());
        for who in heads {
            let card = who.path.strip_suffix("identity").unwrap();
            let of = |end: &str| elements.iter().find(|it| it.path == format!("{card}{end}").as_str());
            let (acts, when) = (of("acts").unwrap(), of("identity/when").unwrap());
            let below = acts.rect[1] >= who.rect[1] + who.rect[3];
            assert!(below || acts.rect[0] >= right(when), "{wide}: {:?} {:?}", when.rect, acts.rect);
        }
    }
}

#[test]
fn a_panel_over_the_chat_has_each_button_once() {
    let mut window = Window::sized((1024.0, 700.0), |app| *app = scene("harbor-side"));
    window.settle();
    let name = texts().toggle_info_panel;
    let elements = window.rt.elements();
    let named =
        |it: &&ElementInfo| !it.exiting && it.path.contains("/panels/") && it.label.as_deref() == Some(name);
    assert_eq!(elements.iter().filter(named).count(), 1);
}

#[test]
fn the_branch_that_is_compared_to_stays_readable_beside_the_diff() {
    for (wide, summed) in [(1280.0, true), (780.0, false)] {
        let mut window = Window::sized((wide, 480.0), |app| *app = scene("harbor-diff-split"));
        window.settle();
        let elements = window.rt.elements();
        let found = |end: &str| elements.iter().find(|it| !it.exiting && it.path.ends_with(end));
        assert_eq!(found("/bar/totals").is_some(), summed, "at {wide}");
        let base = found("/against-trigger").unwrap_or_else(|| panic!("no branch at {wide}"));
        assert!(base.rect[2] >= 85.0, "{:?} at {wide}", base.rect);
    }
}
