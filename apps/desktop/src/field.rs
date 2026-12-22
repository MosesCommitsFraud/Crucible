//! The field that messages are written in.

pub mod inline;
pub mod keys;
pub mod lines;
mod shown;

use crucible_kit::Look;
use rune::{El, Span, TextEdit, text_input};

/// `edit` with its Markdown drawn as it will look, or as it was typed.
pub fn field(edit: &TextEdit, look: &Look, rich: bool) -> El {
    let t = &look.theme.t;
    let field = text_input(edit, look.theme.fonts.prompt)
        .key("input")
        .w_full()
        .wrap_anywhere()
        .color(t.foreground)
        .caret(t.foreground, look.theme.kit.selection());
    if !rich {
        return field.conceal([]).spans(Vec::<Span>::new());
    }
    let shown = shown::shown(edit, look);
    let field = field
        .conceal(shown.hidden)
        .spans(shown.spans)
        .strikes(shown.strikes)
        .line_layouts(shown.layouts)
        .line_fills(shown.fills);
    shown.drawn.into_iter().fold(field, |field, (at, high, what)| field.line_widget(at, high, what))
}
