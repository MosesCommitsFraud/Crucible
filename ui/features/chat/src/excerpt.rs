//! Lines of a file that a message of the user refers to.

use crucible_kit::{Link, Place, split_path};
use crucible_proto::FileQuote;
use crucible_theme::{font, size};
use rune::{Color, Cursor, El, TextStyle, Tx, col, row, text};
use rune_kit::syntax::{Highlighter, lang_for_path};

use crate::view::Rows;

/// So many of the lines are shown.
const LINES: usize = 2;
/// A longer line stays without colors.
const LONGEST: usize = 1_000;

impl<S: 'static> Rows<'_, S> {
    /// The first lines with their numbers. Leads to them in the file.
    pub(crate) fn excerpt(&self, at: usize, it: &FileQuote) -> El {
        let (theme, texts, access) = (&self.look.theme, self.look.texts, self.access);
        let t = &theme.t;
        let (first, last) = it.lines;
        let name = split_path(&it.path).1;
        let lines = if first == last {
            format!("L{first}")
        } else {
            texts.from_to.replacen("{}", &format!("L{first}"), 1).replacen("{}", &format!("L{last}"), 1)
        };
        let title = format!("{name} {lines}");
        let style = TextStyle { size: 12.0, ..font::CODE }.lh(16.0);
        let ink = t.muted_foreground;
        let shown = it.text.lines().take(LINES);
        let numbers = (first..)
            .take(shown.clone().count())
            .map(|it| text(it.to_string()).key(format!("number-{it}")).font(style).color(ink).opacity(0.8));
        let language = lang_for_path(&it.path);
        let code = shown.enumerate().map(|(at, line)| {
            let colored = if line.len() > LONGEST { "" } else { line };
            let found = Highlighter::builtin().highlight(language, colored);
            let line = text(line.to_owned()).key(format!("line-{at}")).font(style).color(ink).opacity(0.9);
            line.spans(theme.syntax.spans(&found, 0)).truncate()
        });
        let (rest, over) = if theme.dark { (0.35, 0.5) } else { (0.1, 0.14) };
        let place = Place { path: it.path.clone(), line: Some(first) };
        col()
            .key(format!("excerpt-{at}"))
            .w_full()
            .px(10.0)
            .py(6.0)
            .gap(2.0)
            .radius(size::CONTROL_RADIUS)
            .fill(Color::BLACK.alpha(rest))
            .hover_fill(Color::BLACK.alpha(over))
            .cursor(Cursor::Pointer)
            .focusable(true)
            .role("button")
            .label(format!("{}, {title}", texts.file_excerpt))
            .on_press(move |state: &mut S, tx: &mut Tx| (access.follow)(state, Link::File(place.clone()), tx))
            .child(text(title).font(font::SMALL_MEDIUM).color(t.foreground.alpha(0.8)).truncate())
            .child(
                row()
                    .w_full()
                    .gap(12.0)
                    .child(col().items_end().children(numbers))
                    .child(col().min_w(0.0).shrink().children(code)),
            )
    }
}
