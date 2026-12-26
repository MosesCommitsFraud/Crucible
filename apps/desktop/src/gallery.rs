//! Every part of `ui/kit` on one page, in each of its states, so that a picture of it shows at once when one of them
//! drifts from the others. Only the debug window has it, as the scene `gallery`.

use crucible_kit::{
    Button, Dots, Kind, Look, Size, Step, ToggleKind, Tone, alert, alert_button, badge, block, button,
    change_bars, chips, counts, empty, file_name, flat, icon_button, keycaps, lit, meter, panel, placeholder,
    raised, separator, shimmer, skeleton, spinner, toggle, toggled, word, working,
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
            does: Dots::Command,
            words: "Ran 2 commands",
            running,
            failed,
            when: Some("10:04 PM".into()),
            bright: false,
            inner: false,
            open: Some(false),
        };
        row().key(key.to_owned()).w_full().px(12.0).child(step.build(look, nothing))
    };
    let dots = |live: bool| {
        let all = [
            Dots::Think,
            Dots::Look,
            Dots::Work,
            Dots::Command,
            Dots::Wait,
            Dots::Several,
            Dots::Done,
            Dots::Failed,
            Dots::Asks,
            Dots::Stopped,
            Dots::Fork,
            Dots::Merge,
        ];
        let sign = |it: Dots| if live { it.live(16.0, theme.text) } else { it.still(16.0, theme.text) };
        row().key(if live { "live" } else { "still" }).gap(8.0).children(all.map(sign))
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
                dots(true),
                dots(false),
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
    // A line for each kind and each size of a button, as wide as the names beside them.
    let named = |name: String, parts: Vec<El>| {
        let label = text(name.clone()).font(font::TINY).color(theme.muted);
        let label = row().key("name").w(144.0).child(label);
        row().key(name).w_full().min_h(40.0).gap(12.0).center_y().flex_wrap().child(label).children(parts)
    };
    let plain = |kind: Kind| {
        let of = |words: &'static str| Button::new(words).kind(kind);
        vec![
            of("Open diff").build(look, nothing).key("plain"),
            of("Add project").glyph(&icons::PLUS).build(look, nothing).key("glyph"),
            Button::sign(&icons::SETTINGS, "Settings")
                .kind(kind)
                .size(Size::Usual)
                .build(look, nothing)
                .key("sign"),
            of("Pressed").on(true).build(look, nothing).key("on"),
            of("Disabled").enabled(false).build(look, nothing).key("off"),
        ]
    };
    let kinds = Kind::ALL.map(|kind| named(format!("{kind:?}"), plain(kind)));
    let sized = |size: Size| {
        let of = |kind: Kind| {
            let words = Button::new("Add project").glyph(&icons::PLUS).kind(kind).size(size);
            words.build(look, nothing).key(format!("{kind:?}"))
        };
        let sign = Button::sign(&icons::SETTINGS, "Settings").kind(Kind::Outline).size(size);
        vec![of(Kind::Main), of(Kind::Outline), of(Kind::Ghost), sign.build(look, nothing).key("sign")]
    };
    let sizes = Size::ALL.map(|size| named(format!("{size:?}"), sized(size)));
    let tones = [
        ("default", Tone::Main),
        ("destructive", Tone::Destructive),
        ("error", Tone::Error),
        ("info", Tone::Info),
        ("outline", Tone::Outline),
        ("secondary", Tone::Secondary),
        ("success", Tone::Success),
        ("warning", Tone::Warning),
        ("label", Tone::Label(theme.hues.violet)),
    ];
    let badges = [false, true].map(|small| {
        let parts = tones.map(|(name, tone)| badge(look, tone, name, small).key(name)).into();
        named(if small { "sm" } else { "default" }.to_owned(), parts)
    });
    let toggles = [ToggleKind::Plain, ToggleKind::Pill, ToggleKind::Outline].map(|kind| {
        let one = |key: &'static str, on| toggle(look, kind, Some(key), None, key, on, nothing).key(key);
        named(format!("{kind:?}"), vec![one("Rest", false), one("Pressed", true)])
    });
    let signs = vec![
        spinner(look, 16.0, theme.text),
        skeleton(look, 16.0).w(224.0),
        row().key("line").w(224.0).child(separator(look)),
    ];
    let alerts = [Tone::Main, Tone::Error, Tone::Info, Tone::Success, Tone::Warning].map(|tone| {
        let retry = alert_button("Retry").build(look, nothing).key("retry");
        let words = "The queue drains oldest first and stops at the first failure.";
        let sign = if tone == Tone::Warning { &icons::TRIANGLE_ALERT } else { &icons::INFO };
        row().key(format!("{tone:?}")).w_full().max_w(560.0).child(alert(
            look,
            tone,
            sign,
            &format!("Alert {tone:?}"),
            words,
            [retry],
        ))
    });
    let nobody = empty(look, &icons::ARCHIVE, "No settled threads", "Threads you settle show up here.", None);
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
                .child(section(("kinds", "Button: kinds", kinds.into())))
                .child(section(("sizes", "Button: sizes", sizes.into())))
                .child(section(("badges", "badge", badges.into())))
                .child(section(("toggles", "toggle", toggles.into())))
                .child(section(("signs", "spinner · skeleton · separator", signs)))
                .child(section((
                    "alerts",
                    "alert",
                    vec![col().key("all").w_full().gap(10.0).children(alerts)],
                )))
                .child(section(("empty", "empty", vec![nobody])))
                .child(section(("blocks", "block · placeholder", vec![block(look, header, Some(body))]))),
        ),
    )
}
