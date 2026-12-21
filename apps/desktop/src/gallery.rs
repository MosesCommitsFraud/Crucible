//! Every part of `ui/kit` on one page, in each of its states, so that a picture of it shows at once when one of them
//! drifts from the others. Only the debug window has it, as the scene `gallery`.

use crucible_kit::{
    Look, Step, block, button, change_bars, chips, counts, file_name, flat, icon_button, keycaps, lit, meter,
    panel, placeholder, raised, shimmer, toggled, word, working,
};
use crucible_theme::{font, icons, size};
use rune::{El, ScrollSpec, col, row, text};

use crate::app::App;

pub fn page(app: &App, look: &Look) -> Option<El> {
    if !app.gallery {
        return None;
    }
    let theme = &look.theme;
    let nothing = |_: &mut App| {};
    let tile = |key: &str, words: &str| {
        row()
            .key(key.to_owned())
            .h(size::ROW)
            .px(12.0)
            .center_y()
            .radius(size::CONTROL_RADIUS)
            .child(text(words.to_owned()).font(font::UI).color(theme.text))
    };
    let lit_tile = row()
        .key("lit")
        .h(size::ROW)
        .px(12.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .child(text("lit").font(font::UI).color(theme.on_primary));
    let file = row().key("file").gap(8.0).center_y().children(file_name(look, "src/log/writer.rs"));
    let step = |key: &str, running: bool, failed: bool| {
        let step = Step {
            glyph: Some(&icons::TERMINAL_2),
            title: "Ran",
            detail: "cargo test log",
            code: true,
            running,
            failed,
            time: Some("2 s".into()),
            open: Some(false),
        };
        row().key(key.to_owned()).w_full().px(12.0).child(step.build(look, nothing))
    };
    let sections = [
        (
            "buttons",
            "button · icon_button · word",
            vec![
                button(look, "Main", true, true, nothing).key("main"),
                button(look, "Plain", false, true, nothing).key("plain"),
                button(look, "Off", false, false, nothing).key("off"),
                icon_button(look, &icons::REFRESH, "Again").key("icon"),
                word(look, "Word").key("word"),
            ],
        ),
        (
            "chips",
            "chips",
            vec![chips(look, "Filter", &[("Open", Some(12)), ("Closed", None), ("All", None)], 0, |_| {
                nothing
            })],
        ),
        (
            "surfaces",
            "raised · lit · flat · toggled",
            vec![
                raised(look, tile("raised", "raised")),
                lit(look, lit_tile, theme.primary),
                flat(look, tile("flat", "flat")),
                toggled(look, tile("on", "toggled on"), true),
                toggled(look, tile("off", "toggled off"), false),
            ],
        ),
        (
            "progress",
            "meter · working · shimmer",
            vec![
                row().key("meter").w(120.0).child(meter(look, 0.6, theme.accent)),
                working(look, theme.muted).key("working"),
                shimmer(look, "Thinking", font::CHAT).key("shimmer"),
            ],
        ),
        (
            "files",
            "file_name · counts · change_bars · keycaps",
            vec![
                file,
                row().key("counts").gap(6.0).children(counts(look, 12, 3)),
                change_bars(look, 12, 3).key("bars"),
                keycaps(look, &["Ctrl".into(), "K".into()]).key("keys"),
            ],
        ),
    ];
    let section = |(key, name, parts): (&str, &str, Vec<El>)| {
        col()
            .key(key.to_owned())
            .w_full()
            .gap(8.0)
            .child(text(name.to_owned()).font(font::SMALL_MEDIUM).color(theme.muted))
            .child(row().key("parts").w_full().gap(10.0).center_y().flex_wrap().children(parts))
    };
    let steps =
        panel(look, [step("done", false, false), step("running", true, false), step("failed", false, true)]);
    let header = row().child(text("block").font(font::UI_MEDIUM).color(theme.text));
    let body = col().h(80.0).w_full().child(placeholder(look, "placeholder"));
    Some(
        col().key("gallery").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec::default()).child(
            col()
                .key("parts")
                .w_full()
                .max_w(760.0)
                .padding(24.0)
                .gap(20.0)
                .child(text("ui/kit").font(font::QUESTION).color(theme.text))
                .children(sections.into_iter().map(section))
                .child(section(("steps", "Step · panel", vec![steps])))
                .child(section(("blocks", "block · placeholder", vec![block(look, header, Some(body))]))),
        ),
    )
}
