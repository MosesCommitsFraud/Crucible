//! How the window looks: light or dark, its theme, its type and how it moves.

use crucible_kit::Look;
use crucible_theme::{font, size};
use rune::{El, col, row, text};

use super::{Settings, group, setting};
use crate::app::App;
use crate::themes;
use crate::typefaces::{self, Slot, Typeface};

mod amount;
mod interface;
mod library;
mod preview;
mod schemes;

pub fn page(app: &App, look: &Look, room: f32, layer: &mut Vec<El>) -> Vec<El> {
    let (texts, now, usual) = (look.texts, app.settings, Settings::default());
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
        colors(app, look, room, layer),
        group(look, "interface", Some(texts.interface), interface::rows(app, look, layer)),
        group(look, "type", Some(texts.typography), fonts.into_iter().chain([ligatures]).collect()),
    ]
}

/// Light and dark, and all themes.
fn colors(app: &App, look: &Look, room: f32, layer: &mut Vec<El>) -> El {
    let title = text(look.texts.color_scheme).key("title").font(font::SECTION).color(look.theme.t.foreground);
    let fault = app.themes.fault(look.texts).map(|it| {
        let words = text(it).key("fault").font(font::SMALL).color(look.theme.error).wrap();
        row().w_full().px(16.0).child(words)
    });
    let editor = themes::editor(app, look, room, layer).map(|it| {
        let t = &look.theme.t;
        it.radius(size::CARD_RADIUS).fill(t.card.alpha(t.card.a * 0.4)).border(1.0, t.border)
    });
    col()
        .key("looks")
        .w_full()
        .pb(32.0)
        .gap(12.0)
        .child(row().key("scheme-head").w_full().h(28.0).px(16.0).center_y().child(title))
        .child(schemes::tiles(app, look, room))
        .child(library::head(look))
        .children(fault)
        .child(library::cards(app, look, room))
        .children(editor)
}

/// The font in itself, and a way back to the one that comes with Crucible.
fn font_line(app: &App, slot: Slot, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let (key, name, detail, chosen) = match slot {
        Slot::Interface => ("font", texts.font_interface, texts.font_interface_detail, app.settings.font),
        Slot::Code => ("code-font", texts.font_code, texts.font_code_detail, app.settings.code_font),
    };
    let reset = chosen.0.map(|_| {
        super::lines::put_back(look, move |app, tx| {
            match slot {
                Slot::Interface => app.settings.font = Typeface::default(),
                Slot::Code => app.settings.code_font = Typeface::default(),
            }
            app.apply_typefaces(tx);
        })
    });
    super::lines::line_with(look, name, Some(detail), reset)
        .key(key)
        .child(typefaces::choice(app, slot, look, layer))
}
