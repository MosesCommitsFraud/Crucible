//! A new session in the same thread: what was said stays to be read, but the agent does not know it any more.

use crucible_kit::{Button, Kind, Look, Size};
use crucible_theme::icons;
use rune::El;

use crate::app::App;
use crate::banner::{plain, told};

impl App {
    pub fn can_clear(&self) -> bool {
        self.open.is_some() && !self.chat.asked().is_empty()
    }

    /// The new session begins with the next message. Until then nothing is lost.
    pub fn clear_session(&mut self) {
        if let Some(thread) = self.open.filter(|_| self.can_clear()) {
            self.cleared.insert(thread);
        }
    }
}

pub fn bar(app: &App, look: &Look) -> Option<El> {
    let thread = app.open.filter(|it| app.cleared.contains(it))?;
    let texts = look.texts;
    let keep = Button::sign(&icons::X, texts.keep_session)
        .kind(Kind::GhostMuted)
        .size(Size::Xs)
        .help(texts.keep_session)
        .build(look, move |app: &mut App| _ = app.cleared.remove(&thread))
        .key("keep");
    let (says, detail) = (texts.clears.to_owned(), texts.clears_detail.to_owned());
    Some(told(look, plain(look, &icons::ERASER), says, detail, vec![keep]).key("cleared"))
}
