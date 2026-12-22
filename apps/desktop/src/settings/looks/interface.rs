//! How strong, how clear and how wide things are drawn, and how they move.

use crucible_kit::Look;
use rune::El;

use super::amount::Amount;
use super::fold::fold;
use crate::app::App;
use crate::settings::lines::{Pick, setting};
use crate::settings::{CONTRAST, ChatWidth, GLASS, PageWidth, SIZES, Settings, pick};
use crate::sliding::{LONGEST, sample};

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
    let panel = setting(
        look,
        "same-panel",
        texts.same_panel,
        Some(texts.same_panel_detail),
        &[texts.off, texts.on],
        (Some(now.same_panel.into()), Some(usual.same_panel.into())),
        |app, at, _| app.settings.same_panel = at == 1,
    );
    let pages = Pick {
        key: "page-width",
        name: texts.page_width,
        detail: Some(texts.page_width_detail),
        choices: &[texts.as_chat, texts.wide, texts.full_width],
        chosen: Some(now.page_width as usize),
        usual: usual.page_width as usize,
        wide: 160.0,
        picture: None,
    };
    let pages = pages.build(app, look, layer, |app, at, _| {
        app.settings.page_width = [PageWidth::Chat, PageWidth::Wide, PageWidth::Full][at.min(2)];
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
    let effort = Pick {
        key: "effort",
        name: texts.effort_display,
        detail: Some(texts.effort_display_detail),
        choices: &[texts.as_word, texts.as_bars],
        chosen: Some(now.effort_bars.into()),
        usual: usual.effort_bars.into(),
        wide: 160.0,
        picture: None,
    };
    let effort = effort.build(app, look, layer, |app, at, _| app.settings.effort_bars = at == 1);
    let slides = Amount {
        key: "slides",
        name: texts.slides,
        detail: texts.slides_detail,
        unit: " ms",
        now: now.slides,
        usual: usual.slides,
        range: (0, LONGEST),
        step: 25,
        place: |app| &mut app.settings.slides,
    };
    let context = setting(
        look,
        "context",
        texts.keeps_context,
        Some(texts.keeps_context_detail),
        &[texts.off, texts.on],
        (Some(now.keeps_context.into()), Some(usual.keeps_context.into())),
        |app, at, _| app.settings.keeps_context = at == 1,
    );
    let more = vec![slides.row(look, Some(sample(app, look))), context];
    let more = fold(app, look, more, |it| &mut it.interface);
    let formulas = setting(
        look,
        "math",
        texts.math,
        Some(texts.math_detail),
        &[texts.off, texts.on],
        (Some(now.math.into()), Some(usual.math.into())),
        |app, at, _| app.settings.math = at == 1,
    );
    vec![
        contrast.row(look, None),
        glass.row(look, None),
        panel,
        width,
        pages,
        super::details::line(app, look, layer),
        super::rows::line(app, look),
        size,
        effort,
        formulas,
        more,
    ]
}
