//! What a slash at the start of a message offers.

use crucible_kit::{Look, Texts};
use crucible_proto::{COMPACT, Command, Delivery};
use crucible_theme::{font, size};
use rune::{Cursor, El, Key, KeyEvent, ScrollSpec, TextEdit, Tx, col, row, text};

use crate::app::App;

/// Lines that are visible without scrolling.
const LINES: f32 = 8.0;

/// Where the keyboard is in the list.
#[derive(Default)]
pub struct Slash {
    line: usize,
    /// What was written when the line was chosen. Anything else starts at the first line.
    written: String,
    /// What was written when the list was closed. It stays closed while that goes on.
    closed: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Offer {
    Model,
    Mode,
    Worktree,
    Compact,
}

impl Offer {
    const ALL: [Self; 4] = [Self::Model, Self::Mode, Self::Worktree, Self::Compact];

    /// Works in every language.
    fn english(self) -> &'static str {
        match self {
            Self::Model => "model",
            Self::Mode => "permissions",
            Self::Worktree => "worktree",
            Self::Compact => "compact",
        }
    }

    fn name(self, texts: &Texts) -> &'static str {
        match self {
            Self::Model => texts.slash_model,
            Self::Mode => texts.slash_mode,
            Self::Worktree => texts.slash_worktree,
            Self::Compact => texts.slash_compact,
        }
    }

    fn detail(self, app: &App, texts: &Texts) -> &'static str {
        match self {
            Self::Model => texts.slash_model_detail,
            Self::Mode => texts.slash_mode_detail,
            Self::Worktree if app.thread().is_some_and(|it| it.branch.is_some()) => texts.move_to_folder,
            Self::Worktree => texts.move_to_worktree,
            Self::Compact => texts.slash_compact_detail,
        }
    }
}

impl App {
    /// The word after the slash, as long as nothing else is written.
    fn slash_word(&self) -> Option<&str> {
        let written = self.draft().text.as_str();
        let word = written.strip_prefix('/').filter(|it| !it.contains(char::is_whitespace))?;
        let closed = self.slash.closed.as_ref().is_some_and(|it| written.starts_with(it));
        // What is written now answers the agent.
        (!closed && self.asked().is_none()).then_some(word)
    }

    pub fn offers(&self, texts: &Texts) -> Vec<Offer> {
        let Some(word) = self.slash_word().map(str::to_lowercase) else { return Vec::new() };
        let fits = |it: &Offer| it.name(texts).starts_with(&word) || it.english().starts_with(&word);
        Offer::ALL.into_iter().filter(|it| fits(it) && self.has(*it)).collect()
    }

    fn has(&self, offer: Offer) -> bool {
        match offer {
            Offer::Model => self.account().is_some_and(|it| !it.models.is_empty()),
            Offer::Mode => self.account().is_some(),
            Offer::Worktree => self.open.is_some_and(|it| self.can_move_thread(it)),
            // Without a session there is nothing to shorten.
            Offer::Compact => {
                let rests = self.open.is_some_and(|it| self.state.active_turn(it).is_none());
                rests && self.thread().is_some_and(|it| it.native.is_some()) && self.untrusted().is_none()
            }
        }
    }

    fn slash_line(&self) -> usize {
        if self.slash.written == self.draft().text { self.slash.line } else { 0 }
    }

    /// While the list is there, the arrows, Enter and Tab belong to it. The caret stays in the text.
    pub fn slash_key(&mut self, key: &KeyEvent, texts: &Texts, tx: &mut Tx) -> bool {
        if !self.draft().text.starts_with('/') {
            self.slash.closed = None;
        }
        let offers = self.offers(texts);
        let (line, last) = (self.slash_line(), offers.len().saturating_sub(1));
        match key.key {
            _ if offers.is_empty() => return false,
            Key::Up | Key::Down => {
                let line = if key.key == Key::Up { line.saturating_sub(1) } else { (line + 1).min(last) };
                self.slash = Slash { line, written: self.draft().text.clone(), closed: None };
                tx.scroll_into_view(line_key(line));
            }
            Key::Enter | Key::Tab if !key.mods.shift => self.take_offer(offers[line.min(last)], tx),
            Key::Escape => self.slash.closed = Some(self.draft().text.clone()),
            _ => return false,
        }
        true
    }

    fn take_offer(&mut self, offer: Offer, tx: &mut Tx) {
        *self.draft_mut() = TextEdit::new("");
        self.slash = Slash::default();
        match (offer, self.open) {
            (Offer::Model, _) => self.pick(tx),
            (Offer::Mode, _) => self.modes.open(),
            (Offer::Worktree, Some(thread)) => self.ask_to_move(thread),
            (Offer::Compact, Some(thread)) => {
                let (text, attachments) = (COMPACT.to_owned(), Vec::new());
                self.run(Command::Send { thread, text, attachments, delivery: Delivery::Queue });
            }
            (Offer::Worktree | Offer::Compact, None) => {}
        }
    }
}

fn line_key(line: usize) -> String {
    format!("slash-{line}")
}

/// The list, for above the text in the same frame. `None` if nothing fits.
pub fn list(app: &App, look: &Look) -> Option<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let offers = app.offers(texts);
    if offers.is_empty() {
        return None;
    }
    let pointed = app.slash_line().min(offers.len() - 1);
    let height = size::ROW * (offers.len() as f32).min(LINES);
    let lines = offers.into_iter().enumerate().map(|(index, offer)| {
        let name = format!("/{}", offer.name(texts));
        let line = row()
            .key(line_key(index))
            .w_full()
            .h(size::ROW)
            .px(8.0)
            .gap(10.0)
            .center_y()
            .radius(6.0)
            .hover(theme.raised)
            .cursor(Cursor::Pointer)
            .role("option")
            .label(name.clone())
            .a11y_selected(index == pointed)
            .child(text(name).key("name").font(font::UI).color(theme.text))
            .child(
                text(offer.detail(app, texts))
                    .key("detail")
                    .font(font::SMALL)
                    .color(theme.muted)
                    .truncate()
                    .shrink(),
            )
            .on_press(move |app: &mut App, tx: &mut Tx| app.take_offer(offer, tx));
        if index == pointed { line.fill(theme.raised) } else { line }
    });
    let lines = col()
        .key("lines")
        .w_full()
        .h(height)
        .role("listbox")
        .label(texts.slash)
        .scroll(ScrollSpec::default())
        .children(lines);
    let frame = col().key("slash").w_full().px(4.0).py(4.0).border_sides([0.0, 0.0, 1.0, 0.0], theme.line);
    Some(frame.child(lines))
}
