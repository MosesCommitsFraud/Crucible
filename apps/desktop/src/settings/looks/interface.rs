//! How strong, how clear and how wide things are drawn, and how they move.

use crucible_kit::Look;
use rune::El;

use super::amount::Amount;
use crate::app::App;
use crate::settings::lines::{Pick, setting};
use crate::settings::{CONTRAST, ChatWidth, GLASS, SIZES, Settings, pick};

pub fn rows(app: &App, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let (texts, now, usual) = (look.texts, app.settings, Settings::default());
    let contrast = Amount {
        key: "contrast",
        name: texts.contrast,
        detail: texts.contrast_detail,
        unit: "%",
        now: now.contrast,
        usual: usual.contrast,
        range: CONTRAST,
        step: 5,
        place: |app| &mut app.settings.contrast,
    };
    let glass = Amount {
        key: "glass",
        name: texts.glass,
        detail: texts.glass_detail,
        unit: "%",
        now: now.glass,
        usual: usual.glass,
        range: GLASS,
        step: 5,
        place: |app| &mut app.settings.glass,
    };
    let width = Pick {
        key: "chat-width",
        name: texts.chat_width,
        detail: Some(texts.chat_width_detail),
        choices: &[texts.comfortable, texts.wide, texts.full_width],
        chosen: Some(now.chat_width as usize),
        usual: usual.chat_width as usize,
        wide: 160.0,
        picture: None,
    };
    let width = width.build(app, look, layer, |app, at, _| {
        app.settings.chat_width = [ChatWidth::Comfortable, ChatWidth::Wide, ChatWidth::Full][at.min(2)];
    });
    let sizes = SIZES.map(|it| format!("{it} %"));
    let sizes = sizes.each_ref().map(String::as_str);
    let place = |it: u16| SIZES.iter().position(|size| *size == it);
    let size = pick(
        app,
        look,
        layer,
        "size",
        (texts.size, Some(texts.size_detail)),
        (&sizes, place(now.size), place(usual.size).unwrap_or_default()),
        |app, at, tx| {
            app.settings.size = SIZES[at.min(SIZES.len() - 1)];
            app.fit_window(tx);
        },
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
    let formulas = setting(
        look,
        "math",
        texts.math,
        Some(texts.math_detail),
        &[texts.off, texts.on],
        (Some(now.math.into()), Some(usual.math.into())),
        |app, at, _| app.settings.math = at == 1,
    );
    vec![contrast.row(look, None), glass.row(look, None), width, size, motion, formulas]
}
