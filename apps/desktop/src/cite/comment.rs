//! What the user says about a part of an answer that they cite. It belongs to the chip in the message.

use std::ops::Range;

use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::{LONGEST_COMMENT, Quote, ThreadId};
use crucible_theme::{font, icons, size};
use rune::{
    Color, Cursor, Cx, El, Key, KeyEvent, TextEdit, TextHighlight, Tx, col, el, icon, row, spacer, text,
};
use rune_kit::{Placement, Popover, TextArea};

use crate::app::App;
use crate::field::chips;

const FIELD: &str = "citation-comment";
/// How wide the card is, and the room around what is in it.
const WIDTH: f32 = 320.0;
const PAD: f32 = 8.0;
/// The pen at the end of a chip and the room it has there. What takes the pointer reaches a bit further.
const PEN: f32 = 12.0;
const ROOM: f32 = 16.0;
const MORE: f32 = (size::TARGET - ROOM) / 2.0;

/// A comment while it is written.
pub struct Commenting {
    /// Whose message it is.
    thread: Option<ThreadId>,
    /// Which of the quotes in it.
    at: usize,
    /// The message as it was before the quote came into it, if it came just now.
    before: Option<String>,
    words: TextEdit,
}

impl Commenting {
    fn fits(&self) -> bool {
        self.words.text.chars().count() <= LONGEST_COMMENT
    }
}

/// The quotes that a message has as chips.
fn cited(edit: &TextEdit) -> impl Iterator<Item = (Range<usize>, Quote)> {
    edit.pills().filter_map(|(range, id)| Some((range, chips::quote(id)?)))
}

/// Names the places of those chips in a field, so that each gets its pen.
pub fn places(field: &str, edit: &TextEdit) -> impl Iterator<Item = TextHighlight> {
    let named = move |(at, (range, _)): (usize, (Range<usize>, Quote))| {
        TextHighlight::new(range, Color::TRANSPARENT).key(format!("{field}-cited-{at}"))
    };
    cited(edit).enumerate().map(named)
}

impl App {
    /// Asks what is to be said about the newest quote in a message, which was `before` until now.
    pub(super) fn comment_on_new(&mut self, thread: Option<ThreadId>, before: String, tx: &mut Tx) {
        let Some(at) = self.drafts.get(&thread).and_then(|it| cited(it).count().checked_sub(1)) else {
            return;
        };
        self.commenting = Some(Commenting { thread, at, before: Some(before), words: TextEdit::new("") });
        tx.focus_when_shown(FIELD, false);
    }

    pub fn comment_on(&mut self, thread: Option<ThreadId>, at: usize) {
        let Some((_, quote)) = self.drafts.get(&thread).and_then(|it| cited(it).nth(at)) else { return };
        let mut words = TextEdit::new(quote.comment);
        words.set_caret(words.text.len());
        self.commenting = Some(Commenting { thread, at, before: None, words });
    }

    /// Whether the words that are cited just now are still selected.
    pub(super) fn comments_on_selected(&self) -> bool {
        self.commenting.as_ref().is_some_and(|it| it.before.is_some())
    }

    fn stop_commenting(&mut self, thread: Option<ThreadId>, tx: &mut Tx) {
        self.unselect(tx);
        if thread == self.open {
            // Other fields have the same key.
            tx.focus_when_shown_in("composer", "input", false);
        } else {
            self.aside.focus = true;
            self.focus_aside(tx);
        }
        self.save();
    }

    /// Puts the comment into the message. One that is too long stays open.
    fn keep_comment(&mut self, tx: &mut Tx) -> bool {
        let Some(it) = self.commenting.take_if(|it| it.fits()) else { return false };
        let found = self.drafts.get(&it.thread).and_then(|edit| cited(edit).nth(it.at));
        if let Some((edit, (range, quote))) = self.drafts.get_mut(&it.thread).zip(found) {
            let comment = it.words.text.trim();
            if comment != quote.comment {
                let (caret, long) = (edit.focus, edit.text.len());
                let after = long - caret.max(range.end).min(long);
                chips::put(edit, range, &Quote { comment: comment.to_owned(), ..quote }.written());
                edit.set_caret(edit.text.len() - after);
            }
        }
        self.stop_commenting(it.thread, tx);
        true
    }

    fn send_comment(&mut self, tx: &mut Tx) {
        let Some(thread) = self.commenting.as_ref().map(|it| it.thread) else { return };
        if !self.keep_comment(tx) {
            return;
        }
        if thread == self.open {
            self.send();
        } else {
            self.send_aside(self.delivery_aside(false));
        }
    }

    /// Without the comment, a quote that came just now goes as well.
    fn leave_comment(&mut self, tx: &mut Tx) {
        let Some(it) = self.commenting.take() else { return };
        if let Some(before) = it.before {
            let edit = self.editing(before);
            self.drafts.insert(it.thread, edit);
        }
        self.stop_commenting(it.thread, tx);
    }

    fn comment_key(&mut self, key: &KeyEvent, tx: &mut Tx) -> bool {
        match key.key {
            Key::Escape => self.leave_comment(tx),
            Key::Enter if key.mods.shift => return false,
            Key::Enter if key.mods.ctrl || key.mods.cmd => self.send_comment(tx),
            Key::Enter => {
                self.keep_comment(tx);
            }
            _ => return false,
        }
        true
    }
}

/// The pens at the quotes in both messages, and the card in which one is written about.
pub fn view(app: &App, look: &Look, cx: &Cx<App>, layer: &mut Vec<El>) {
    // Nothing is changed in a message that is about to go, and an answer to a question has no quotes.
    let main = (!app.held() && app.question().is_none()).then_some(("main", app.open, "text/input"));
    let aside = app.aside().map(|it| ("aside", Some(it.id), "write"));
    for (name, thread, field) in main.into_iter().chain(aside) {
        let Some(edit) = app.drafts.get(&thread) else { continue };
        for (at, (_, quote)) in cited(edit).enumerate() {
            let open = app.commenting.as_ref().filter(|it| it.thread == thread && it.at == at);
            let chip = cx.layout(&format!("{name}-cited-{at}"));
            let seen = cx.layout(field).zip(chip).filter(|(room, chip)| {
                let middle = chip[1] + chip[3] / 2.0;
                (room[1]..room[1] + room[3]).contains(&middle)
            });
            let pen = seen.map(|(_, [x, y, w, h])| [x + w - ROOM, y + (h - ROOM) / 2.0, ROOM, ROOM]);
            if let Some([x, y, ..]) = pen {
                let face =
                    pencil(!quote.comment.is_empty(), look).on_press(move |app: &mut App, tx: &mut Tx| {
                        app.comment_on(thread, at);
                        tx.focus_when_shown(FIELD, false);
                    });
                layer.push(face.key(format!("{name}-comment-{at}")).absolute(x - MORE, y - MORE));
            }
            if let Some(it) = open {
                let words = it.before.as_ref().and_then(|_| cx.selection_rects().last().copied());
                if let Some(place) = words.or(pen) {
                    card(it, place, words.is_some(), look, layer);
                }
            }
        }
    }
}

fn pencil(has: bool, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let says = if has { texts.cite_edit_comment } else { texts.cite_add_comment };
    let pen = icon(&icons::PENCIL, PEN).color(t.muted_foreground).a11y_hidden();
    let face = row().key("face").size(ROOM, ROOM).center().radius(4.0).child(pen);
    row()
        .size(size::TARGET, size::TARGET)
        .center()
        .hover_group()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(says)
        .help(says)
        .focusable(true)
        .child(face.group_fill(t.muted_foreground.alpha(0.17)))
}

/// Below the words that are cited, or above the chip.
fn card(it: &Commenting, place: [f32; 4], below: bool, look: &Look, layer: &mut Vec<El>) {
    let (theme, texts) = (&look.theme, look.texts);
    let fits = it.fits();
    let words = TextArea::new(&it.words)
        .plain()
        .label(texts.cite_comment)
        .placeholder(texts.cite_comment_hint)
        .auto_grow(2, 7)
        .width(None)
        .on_edit(|app: &mut App| match app.commenting.as_mut() {
            Some(it) => &mut it.words,
            None => &mut app.list.search,
        })
        .on_key_preview(|app: &mut App, key: &KeyEvent, tx: &mut Tx| app.comment_key(key, tx))
        .build(&theme.kit)
        .key(FIELD);
    let longest = texts.grouped(LONGEST_COMMENT as u64);
    let warning = (!fits).then(|| {
        let says = texts.comment_too_long.replace("{}", &longest);
        text(says).key("too-long").role("status").font(font::SMALL).color(theme.t.destructive).wrap()
    });
    let cancel = Button::new(texts.cancel).kind(Kind::Outline).size(Size::Xs);
    let cancel = cancel.build(look, |app: &mut App, tx: &mut Tx| app.leave_comment(tx)).key("cancel");
    let save = Button::new(if fits { texts.save } else { texts.shorten_comment })
        .kind(Kind::Main)
        .size(Size::Xs)
        .enabled(fits);
    let save = save.build(look, |app: &mut App, tx: &mut Tx| {
        app.keep_comment(tx);
    });
    let buttons = row().w_full().gap(8.0).child(spacer()).child(cancel).child(save.key("save"));
    let body = col().w_full().gap(PAD).child(words).children(warning).child(buttons);
    let [x, y, w, h] = place;
    let place = if below { Placement::BottomEnd } else { Placement::TopEnd };
    let anchor = Popover::new("comment")
        .trigger(el().size(w.max(1.0), h))
        .label(texts.cite_edit_comment)
        .open(true)
        .on_close_tx(|app: &mut App, tx: &mut Tx| {
            app.keep_comment(tx);
        })
        .placement(place)
        .padding(PAD)
        .width(WIDTH)
        .child(body)
        .build(&theme.kit, layer);
    layer.push(anchor.absolute(x, y));
}
