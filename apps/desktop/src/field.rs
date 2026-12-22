//! The field that messages are written in.

pub mod chips;
pub mod code;
pub mod inline;
pub mod keys;
pub mod lines;
mod press;
pub mod shown;

use crucible_kit::Look;
use rune::{El, Span, TextEdit, text_input};

use crate::app::App;

/// A longer text, such as a log that was pasted, stays as it is, or every key would take long.
const MOST: usize = 40_000;

/// Room beside the text for the edge of a block of code.
pub const EDGE: f32 = 1.0;

/// What is written, with its Markdown drawn as it will look or as it was typed.
pub fn field(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let edit = app.draft();
    let field = plain(app, edit, "main", look);
    if !app.settings.rich_text || edit.text.len() > MOST {
        return field;
    }
    let mut shown = shown::shown(edit, look, |at| code::header(app, at, look, layer));
    shown.spans.extend(names(edit));
    let field = field
        .conceal(shown.hidden)
        .replace_ranges(shown.replaced)
        .spans(shown.spans)
        .strikes(shown.strikes)
        .line_layouts(shown.layouts)
        .line_fills(shown.fills)
        .pt(shown.around[0])
        .pb(shown.around[1]);
    shown.drawn.into_iter().fold(field, |field, (at, high, what)| field.line_widget(at, high, what))
}

fn names(edit: &TextEdit) -> impl Iterator<Item = Span> {
    edit.pills().map(|(it, _)| Span::new(it.start, it.end).weight(500.0))
}

/// What is written as it was typed, with chips for files and skills. `name` tells the fields of a window apart.
pub fn plain(app: &App, edit: &TextEdit, name: &str, look: &Look) -> El {
    let t = &look.theme.t;
    let logos = chips::logos(app, edit);
    text_input(edit, look.theme.fonts.prompt)
        .key("input")
        .w_full()
        .wrap_anywhere()
        .px(EDGE)
        .color(t.foreground)
        .caret(t.foreground, look.theme.kit.selection())
        .pill_style({
            let look = look.clone();
            move |id| chips::look(id, &logos, &look)
        })
        .pill_image({
            let dark = look.theme.dark;
            move |id| chips::picture(id, dark)
        })
        .pill_copy_text(|id| Some(id.to_owned()))
        .conceal([])
        .text_highlights(crate::cite::comment::places(name, edit))
        .spans(names(edit).collect::<Vec<_>>())
}
