//! How the window looks: light or dark, its theme, its type and how it moves.

use crucible_kit::{Button, Kind, Look, Size};
use crucible_theme::icons;
use rune::{El, Tx};

use super::{Brightness, SIZES, Settings, group, line, pick, setting};
use crate::app::App;
use crate::themes;
use crate::typefaces::{self, Slot, Typeface};

const BRIGHTNESS: [Brightness; 3] = [Brightness::System, Brightness::Light, Brightness::Dark];

pub fn page(app: &App, look: &Look, room: f32, layer: &mut Vec<El>) -> Vec<El> {
    let (texts, now, usual) = (look.texts, app.settings, Settings::default());
    let sizes = SIZES.map(|it| format!("{it} %"));
    let sizes = sizes.each_ref().map(String::as_str);
    let place = |it: u16| SIZES.iter().position(|size| *size == it);
    let brightness = setting(
        look,
        "brightness",
        texts.brightness,
        None,
        &[texts.like_system, texts.light, texts.dark],
        (Some(now.brightness as usize), Some(0)),
        |app, at, tx| {
            app.settings.brightness = BRIGHTNESS[at.min(BRIGHTNESS.len() - 1)];
            tx.set_color_scheme(app.settings.scheme());
        },
    );
    let size = pick(
        app,
        look,
        layer,
        "size",
        (texts.size, None),
        (&sizes, place(now.size), place(usual.size).unwrap_or_default()),
        |app, at, tx| {
            app.settings.size = SIZES[at.min(SIZES.len() - 1)];
            app.fit_window(tx);
        },
    );
    let width = pick(
        app,
        look,
        layer,
        "chat-width",
        (texts.chat_width, None),
        (&[texts.normal, texts.wide], Some(now.wide.into()), usual.wide.into()),
        |app, at, _| app.settings.wide = at == 1,
    );
    let motion = pick(
        app,
        look,
        layer,
        "motion",
        (texts.motion, Some(texts.motion_detail)),
        (&[texts.calm, texts.lively], Some(now.lively.into()), usual.lively.into()),
        |app, at, _| app.settings.lively = at == 1,
    );
    let ligatures = setting(
        look,
        "ligatures",
        texts.ligatures,
        Some(texts.ligatures_detail),
        &[texts.off, texts.on],
        (Some(now.ligatures.into()), Some(usual.ligatures.into())),
        |app, at, _| app.settings.ligatures = at == 1,
    );
    let fonts = [Slot::Interface, Slot::Code].map(|it| font_line(app, it, look, layer));
    vec![
        group(
            look,
            "looks",
            Some(texts.theme),
            vec![brightness, themes::section(app, look, room - 32.0, layer)],
        ),
        group(look, "display", Some(texts.display), vec![size, width, motion]),
        group(look, "text", Some(texts.fonts), fonts.into_iter().chain([ligatures]).collect()),
    ]
}

/// The font in itself, and a way back to the one that comes with Crucible.
fn font_line(app: &App, slot: Slot, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let (key, name, chosen) = match slot {
        Slot::Interface => ("font", texts.font_interface, app.settings.font),
        Slot::Code => ("code-font", texts.font_code, app.settings.code_font),
    };
    let reset = chosen.0.map(|_| {
        Button::sign(&icons::ARROW_BACK_UP, texts.reset)
            .kind(Kind::GhostMuted)
            .size(Size::Xs)
            .build(look, move |app: &mut App, tx: &mut Tx| {
                match slot {
                    Slot::Interface => app.settings.font = Typeface::default(),
                    Slot::Code => app.settings.code_font = Typeface::default(),
                }
                app.apply_typefaces(tx);
            })
            .key("reset")
    });
    line(look, name, None).key(key).children(reset).child(typefaces::choice(app, slot, look, layer))
}
