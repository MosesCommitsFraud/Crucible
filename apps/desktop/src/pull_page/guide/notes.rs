//! What an agent explains about single lines, with the letters that stand below these.

use crucible_kit::Look;
use crucible_proto::Stop;
use crucible_theme::font;
use rune::{El, TextStyle, col, row, spacer, text};

use super::{prose, small};
use crate::guides::letter;

pub fn notes(stop: &Stop, look: &Look) -> Option<El> {
    if stop.notes.is_empty() {
        return None;
    }
    let (t, texts) = (&look.theme.t, look.texts);
    let mono = TextStyle { size: 10.0, line_height: 16.0, ..look.theme.fonts.code };
    let head = row()
        .key("head")
        .w_full()
        .gap(8.0)
        .child(text(texts.stop_notes).font(font::SMALL_MEDIUM).color(t.foreground))
        .child(spacer())
        .child(small((texts.stop_note_count)(stop.notes.len()), t.muted_foreground).key("count"));
    let rows = stop.notes.iter().enumerate().map(|(at, it)| {
        let file = it.path.rsplit('/').next().unwrap_or(&it.path);
        let place = text(format!("{file}:{}", it.line)).key("place").font(mono).color(t.muted_foreground);
        let title = text(it.title.clone()).key("title").font(font::SMALL_MEDIUM).color(t.foreground);
        let top = row().key("top").w_full().flex_wrap().gap(8.0);
        let top = top.child(title.wrap().shrink()).child(place.truncate());
        let body = (!it.body.trim().is_empty())
            .then(|| prose(&format!("note-{at}"), &it.body, font::SMALL, t.muted_foreground, look));
        let words = col().key("words").w(0.0).grow(1.0).gap(2.0).child(top).children(body);
        row()
            .key(format!("note-{at}"))
            .w_full()
            .gap(8.0)
            .items_start()
            .child(crucible_diff::sign(&letter(at), look))
            .child(words)
    });
    let list = col().key("list").w_full().gap(12.0).children(rows.collect::<Vec<_>>());
    Some(col().key("notes").w_full().gap(8.0).child(head).child(list))
}
