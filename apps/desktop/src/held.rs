//! A message sent while its images are still made ready: it waits for them, unless something about it changes.

use crucible_kit::{Button, KeepsFocus, Kind, Look, Size, working};
use crucible_proto::{Command, Delivery, ProjectId, ThreadId};
use crucible_theme::{font, size};
use rune::{El, Key, KeyEvent, row, text};

use crate::app::{App, Setup};
use crate::field::chips;

pub struct Held {
    /// What it was written for.
    draft: Option<ThreadId>,
    delivery: Delivery,
    text: String,
    setup: (Option<String>, Setup, Option<ProjectId>),
}

impl App {
    /// Whether the message that is written waits for its images.
    pub fn held(&self) -> bool {
        self.held.as_ref().is_some_and(|it| it.draft == self.open && self.is_as_held(it))
    }

    fn is_as_held(&self, held: &Held) -> bool {
        let text = self.drafts.get(&held.draft).map(chips::source).unwrap_or_default();
        text == held.text && (held.draft != self.open || self.sent_with() == held.setup)
    }

    fn sent_with(&self) -> (Option<String>, Setup, Option<ProjectId>) {
        (self.account().map(|it| it.id.clone()), self.setup(), self.project())
    }

    pub fn hold(&mut self, delivery: Delivery) {
        let text = self.drafts.get(&self.open).map(chips::source).unwrap_or_default();
        self.held = Some(Held { draft: self.open, delivery, text, setup: self.sent_with() });
    }

    pub fn stop_holding(&mut self, draft: Option<ThreadId>) {
        self.held.take_if(|it| it.draft == draft);
    }

    /// Sends what waited for the last image of this draft.
    pub fn send_held(&mut self, draft: Option<ThreadId>) {
        let ready = self.attached.get(&draft).is_none_or(|it| it.pending == 0);
        let Some(held) = self.held.take_if(|it| ready && it.draft == draft) else { return };
        if !self.is_as_held(&held) {
            return;
        }
        match draft {
            _ if draft == self.open => self.send_as(held.delivery),
            Some(thread) if self.changing(thread).is_none() => self.send_there(thread, held),
            _ => {}
        }
    }

    /// The same for a thread that was left meanwhile.
    fn send_there(&mut self, thread: ThreadId, held: Held) {
        let attachments = self.attached.remove(&Some(thread)).map(|it| it.files).unwrap_or_default();
        self.drafts.remove(&Some(thread));
        let quote = self.replies.remove(&thread).map(|it| it.written() + " ").unwrap_or_default();
        let text = quote + held.text.trim();
        let delivery = if self.cleared.remove(&thread) { Delivery::Fresh } else { held.delivery };
        self.run(Command::Send { thread, text, attachments, delivery });
        self.save();
    }

    /// Escape takes it back. So does another word, also if that is deleted again.
    pub fn held_key(&mut self, key: &KeyEvent) -> bool {
        let held = self.held();
        let back = key.key == Key::Escape && held;
        if back || !held {
            self.stop_holding(self.open);
        }
        back
    }
}

pub fn bar(app: &App, look: &Look) -> Option<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let pending = app.attached.get(&app.open).filter(|_| app.held())?.pending;
    let said = match pending {
        1 => texts.held_for_image.to_owned(),
        _ => texts.held_for_images.replacen("{}", &pending.to_string(), 1),
    };
    let said = text(said).key("said").font(font::SMALL_MEDIUM).color(t.foreground).truncate().shrink();
    let hint = text(texts.held_hint).key("hint").font(font::SMALL).color(t.muted_foreground).truncate();
    let words = row().key("words").w(0.0).grow(1.0).gap(8.0).center_y().child(said);
    let sign = row().key("sign").size(size::TARGET, size::TARGET).center();
    let cancel = Button::new(texts.cancel).kind(Kind::Ghost).size(Size::Xs);
    let cancel = cancel.build(look, |app: &mut App| app.held = None).key("cancel").keeps_focus();
    let line = row().key("held").w_full().min_h(size::TARGET).py(1.0).gap(4.0).center_y();
    Some(
        line.child(sign.child(working(look, t.muted_foreground)))
            .child(words.child(hint.w(0.0).grow(1.0)))
            .child(cancel),
    )
}
