//! What a slash at the start of a message offers.

use crucible_kit::{Look, Texts};
use crucible_proto::{COMPACT, Command, Delivery, ProjectId, Skill};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Icon, Key, KeyEvent, ScrollSpec, Tx, col, icon, row, spacer, text};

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
    Effort,
    Mode,
    Worktree,
    Compact,
    Undo,
    Redo,
    Fork,
    /// One of [`App::known_skills`].
    Skill(usize),
}

impl Offer {
    const ALL: [Self; 8] = [
        Self::Model,
        Self::Effort,
        Self::Mode,
        Self::Undo,
        Self::Redo,
        Self::Fork,
        Self::Worktree,
        Self::Compact,
    ];

    /// Works in every language.
    fn english(self) -> &'static str {
        match self {
            Self::Skill(_) => "",
            Self::Model => "model",
            Self::Effort => "effort",
            Self::Mode => "permissions",
            Self::Worktree => "worktree",
            Self::Compact => "compact",
            Self::Undo => "undo",
            Self::Redo => "redo",
            Self::Fork => "fork",
        }
    }

    fn name(self, app: &App, texts: &Texts) -> String {
        let name = match self {
            Self::Skill(index) => {
                return app.known_skills().get(index).map_or_else(String::new, |it| it.text.clone());
            }
            Self::Model => texts.slash_model,
            Self::Effort => texts.slash_effort,
            Self::Mode => texts.slash_mode,
            Self::Worktree => texts.slash_worktree,
            Self::Compact => texts.slash_compact,
            Self::Undo => texts.slash_undo,
            Self::Redo => texts.slash_redo,
            Self::Fork => texts.slash_fork,
        };
        format!("/{name}")
    }

    fn sign(self) -> &'static Icon {
        match self {
            Self::Skill(_) => &icons::BOLT,
            Self::Model => &icons::ROBOT,
            Self::Effort => &icons::BRAIN,
            Self::Mode => &icons::SHIELD,
            Self::Worktree => &icons::ARROWS_EXCHANGE,
            Self::Compact => &icons::LIST_DETAILS,
            Self::Undo => &icons::ARROW_BACK_UP,
            Self::Redo => &icons::REFRESH,
            Self::Fork => &icons::GIT_FORK,
        }
    }

    fn detail(self, app: &App, texts: &Texts) -> String {
        let detail = match self {
            Self::Skill(index) => app.known_skills().get(index).map_or("", |it| it.detail.trim()),
            Self::Model => texts.slash_model_detail,
            Self::Effort => texts.slash_effort_detail,
            Self::Mode => texts.slash_mode_detail,
            Self::Worktree if app.thread().is_some_and(|it| it.branch.is_some()) => texts.move_to_folder,
            Self::Worktree => texts.move_to_worktree,
            Self::Compact => texts.slash_compact_detail,
            Self::Undo => texts.slash_undo_detail,
            Self::Redo => texts.slash_redo_detail,
            Self::Fork => texts.slash_fork_detail,
        };
        detail.lines().next().unwrap_or_default().to_owned()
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
        let fits =
            |it: &Offer| it.name(self, texts)[1..].starts_with(&word) || it.english().starts_with(&word);
        let own = Offer::ALL.into_iter().filter(|it| fits(it) && self.has(*it));
        let skills = self.known_skills().iter().enumerate();
        let skills = skills.filter(|(_, it)| it.name.to_lowercase().contains(&word));
        own.chain(skills.map(|(index, _)| Offer::Skill(index))).collect()
    }

    /// What the agent of the open thread can do, or the one that a new thread would get.
    fn skills_of(&self) -> Option<(String, Option<ProjectId>)> {
        let project = if self.open.is_some() { self.thread()?.project } else { self.project() };
        Some((self.account()?.id.clone(), project))
    }

    pub fn known_skills(&self) -> &[Skill] {
        self.skills_of().and_then(|it| self.skills.get(&it)).map_or(&[], Vec::as_slice)
    }

    pub fn look_at_skills(&self) {
        if let (Some((account, project)), Some(link)) = (self.skills_of(), &self.link) {
            link.skills(account, project);
        }
    }

    fn has(&self, offer: Offer) -> bool {
        match offer {
            Offer::Model => self.account().is_some_and(|it| !it.models.is_empty()),
            Offer::Effort => self.account().is_some_and(|it| !it.capabilities.efforts.is_empty()),
            Offer::Mode => self.account().is_some(),
            Offer::Worktree => self.open.is_some_and(|it| self.has_other_place(it)),
            Offer::Undo => self.takes_back().is_some(),
            Offer::Redo => self.rewound().is_some(),
            Offer::Fork => self.forks() && !self.chat.asked().is_empty(),
            Offer::Skill(index) => index < self.known_skills().len(),
            // Without a session there is nothing to shorten.
            Offer::Compact => {
                self.thread().is_some_and(|it| it.native.is_some()) && self.untrusted().is_none()
            }
        }
    }

    /// Whether this only works once the agent is done. It is shown nevertheless, so that nobody looks for it.
    fn waits(&self, offer: Offer) -> bool {
        matches!(offer, Offer::Worktree | Offer::Compact | Offer::Undo | Offer::Fork)
            && self.open.is_some_and(|it| self.state.active_turn(it).is_some())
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
        if self.waits(offer) {
            return;
        }
        // The words that go with a skill are still to come.
        let text = match offer {
            Offer::Skill(index) => {
                self.known_skills().get(index).map_or_else(String::new, |it| format!("{} ", it.text))
            }
            _ => String::new(),
        };
        self.draft_mut().replace_text(text);
        self.slash = Slash::default();
        match (offer, self.open) {
            (Offer::Model, _) => self.pick(tx),
            (Offer::Effort, _) => self.pick_effort(tx),
            (Offer::Mode, _) => self.modes.open(),
            (Offer::Worktree, Some(thread)) => self.ask_to_move(thread),
            (Offer::Compact, Some(thread)) => {
                let (text, attachments) = (COMPACT.to_owned(), Vec::new());
                self.run(Command::Send { thread, text, attachments, delivery: Delivery::Queue });
            }
            (Offer::Undo, _) => {
                if let Some(turn) = self.takes_back() {
                    self.rewind(turn, tx);
                }
            }
            (Offer::Redo, _) => self.bring_back(),
            (Offer::Fork, _) => self.fork(None),
            (Offer::Worktree | Offer::Compact, None) | (Offer::Skill(_), _) => {}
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
        let (name, waits) = (offer.name(app, texts), app.waits(offer));
        let detail = if waits { texts.once_done.to_owned() } else { offer.detail(app, texts) };
        let line = row()
            .key(line_key(index))
            .w_full()
            .h(size::ROW)
            .px(8.0)
            .gap(10.0)
            .center_y()
            .radius(6.0)
            .hover(theme.pointed)
            .cursor(Cursor::Pointer)
            .role("option")
            .label(name.clone())
            .a11y_selected(index == pointed)
            .aria_disabled(waits)
            .child(icon(offer.sign(), size::ICON).key("sign").color(theme.muted).a11y_hidden())
            .child(
                text(name)
                    .key("name")
                    .font(font::UI)
                    .color(if waits { theme.on_pointed } else { theme.text })
                    .truncate(),
            )
            .child(spacer())
            .child(text(detail).key("detail").font(font::SMALL).color(theme.on_pointed).truncate().shrink())
            .on_press(move |app: &mut App, tx: &mut Tx| app.take_offer(offer, tx));
        if index == pointed { line.fill(theme.pointed) } else { line }
    });
    let lines = col()
        .key("lines")
        .w_full()
        .h(height)
        .role("listbox")
        .label(texts.slash)
        .scroll(ScrollSpec::default())
        .children(lines);
    let frame = col().key("slash").w_full().px(4.0).py(4.0);
    Some(frame.child(lines))
}
