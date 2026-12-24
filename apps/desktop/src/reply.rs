//! A message about one answer of the agent, which is said above the field until it is sent.

use crucible_chat::opening;
use crucible_kit::{Button, KeepsFocus, Kind, Look, Size};
use crucible_proto::{ItemId, ItemKind, Quote};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Tx, icon, row, text};

use crate::app::App;

impl App {
    pub fn can_reply(&self) -> bool {
        self.open.is_some() && self.question().is_none()
    }

    pub fn reply_to(&mut self, item: ItemId, tx: &mut Tx) {
        let Some(thread) = self.open else { return };
        let found = self.chat.items().iter().find(|it| it.id == item);
        let Some(ItemKind::Text { text }) = found.map(|it| &it.kind) else { return };
        self.replies.insert(thread, Quote::new(item, opening(text)));
        // Other fields have the same key.
        tx.focus_when_shown_in("composer", "input", false);
    }

    pub fn reply(&self) -> Option<&Quote> {
        self.replies.get(&self.open?).filter(|it| self.can_reply() && self.has_answer(it.item))
    }

    /// What is sent, with the answer it is about before it.
    pub fn with_reply(&mut self, text: String) -> String {
        let said = self.reply().map(|it| it.written() + " ");
        self.open.and_then(|it| self.replies.remove(&it));
        said.unwrap_or_default() + &text
    }

    fn leave_reply(&mut self) {
        self.open.and_then(|it| self.replies.remove(&it));
    }
}

pub fn bar(app: &App, look: &Look) -> Option<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let quote = app.reply()?;
    let (item, words) = (quote.item, quote.line());
    let said = text(texts.replying_to).key("said").font(font::SMALL_MEDIUM).color(t.foreground);
    let answer = row()
        .key("answer")
        .w(0.0)
        .grow(1.0)
        .min_h(size::TARGET)
        .center_y()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(words.clone())
        .focusable(true)
        .keeps_focus()
        .on_press(move |app: &mut App, tx: &mut Tx| app.show_answer(item, tx))
        .child(text(words).font(font::SMALL).color(t.muted_foreground).truncate());
    let leave = Button::sign(&icons::X, texts.leave_reply).kind(Kind::GhostMuted).size(Size::Xs);
    let leave = leave.build(look, App::leave_reply).key("leave");
    let both = row().key("both").w(0.0).grow(1.0).gap(8.0).center_y().child(said).child(answer);
    let sign = icon(&icons::REPLY, 14.0).color(t.muted_foreground).a11y_hidden();
    let line = row().key("reply").w_full().pl(14.0).pr(8.0).pt(6.0).gap(9.0).center_y();
    Some(line.child(sign).child(both).child(leave))
}
