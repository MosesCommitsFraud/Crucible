//! The same for lines that are marked in a file.

use crucible_diff::Comment;
use crucible_files::CODE;
use crucible_kit::{Button, Kind, Look, Size, Texts};
use crucible_proto::FileQuote;
use crucible_theme::icons;
use rune::{Cx, El, Tx};

use super::{FIRST, bar, place};
use crate::app::App;

impl App {
    /// Puts the marked lines of the open file into the message that is being written.
    pub fn cite_lines(&mut self, tx: &mut Tx) {
        let Some(marked) = self.files.marked() else { return };
        self.files.unmark();
        self.add_to_draft(&(marked.written() + " "), tx);
        self.save();
    }

    /// Puts changed lines into the message, and what was written about them.
    pub fn quote_change(&mut self, it: Comment, texts: &'static Texts, tx: &mut Tx) {
        if it.removed {
            // They are not in the file any more, so nothing could lead to them.
            let place = format!("`{}`, {} ({}):\n\n", it.path, it.lines(texts), texts.before);
            self.quote(&place, &it.code, tx);
        } else {
            let lines = (it.from as usize, it.to as usize);
            let quote = FileQuote { path: it.path, lines, text: it.code };
            self.add_to_draft(&(quote.written() + " "), tx);
        }
        if !it.text.is_empty() {
            self.add_to_draft(&(it.text + " "), tx);
        }
        self.save();
    }

    fn can_cite_lines(&self) -> bool {
        self.panel.open && self.panel.shown.is_files() && self.question().is_none()
    }
}

pub fn tools(app: &App, look: &Look, cx: &Cx<App>, layer: &mut Vec<El>) {
    let Some(marked) = app.files.marked().filter(|_| app.can_cite_lines()) else { return };
    let lines = cx.field_selection_rects(CODE);
    let (Some(first), Some(last)) = (lines.first(), lines.last()) else { return };
    let Some(room) = cx.layout(&crucible_files::place(&marked.path)) else { return };
    // Scrolled away with the lines.
    if last[1] + last[3] <= room[1] || first[1] >= room[1] + room[3] {
        return;
    }
    let sized = cx.layout("cite").map_or(FIRST, |it| [it[2], it[3]]);
    let left = lines.iter().map(|it| it[0]).fold(f32::INFINITY, f32::min);
    let at = place(room, sized, [first[1], last[1] + last[3]], left, None);
    let texts = look.texts;
    let quote = Button::new(texts.quote_lines).glyph(&icons::QUOTE).kind(Kind::Ghost).size(Size::Sm);
    let quote =
        quote.help(texts.quote_lines_help).build(look, |app: &mut App, tx: &mut Tx| app.cite_lines(tx));
    layer.push(bar(look, at).child(quote.key("lines")));
}
