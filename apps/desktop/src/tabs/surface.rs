//! What a new tab can show.

use crucible_kit::Texts;
use crucible_theme::icons;
use rune::{Icon, Key, KeyEvent, Tx};

use super::Tab;
use crate::app::App;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    Browser,
    Terminal,
    Files,
    Changes,
    /// The one of the thread's branch.
    Pull,
    Links,
    Pulls,
    Issues,
    Subagents,
    Side,
}

impl Surface {
    pub const ALL: [Self; 10] = [
        Self::Browser,
        Self::Terminal,
        Self::Files,
        Self::Changes,
        Self::Pull,
        Self::Links,
        Self::Pulls,
        Self::Issues,
        Self::Subagents,
        Self::Side,
    ];

    pub fn name(self, texts: &'static Texts) -> &'static str {
        match self {
            Self::Browser => texts.browser,
            Self::Terminal => texts.terminal,
            Self::Files => texts.files_tab,
            Self::Changes => texts.diff,
            Self::Pull => texts.pull_request,
            Self::Links => texts.linked_items,
            Self::Pulls => texts.pull_requests,
            Self::Issues => texts.issues,
            Self::Subagents => texts.subagents,
            Self::Side => texts.side_chat,
        }
    }

    pub fn sign(self) -> &'static Icon {
        match self {
            Self::Browser => &icons::EARTH,
            Self::Terminal => &icons::SQUARE_TERMINAL,
            Self::Files => &icons::FILES,
            Self::Changes => &icons::FILE_DIFF,
            Self::Pull | Self::Pulls => &icons::GIT_PULL_REQUEST_ARROW,
            Self::Links => &icons::LINK_2,
            Self::Issues => &icons::CIRCLE_DOT,
            Self::Subagents => &icons::AGENT,
            Self::Side => &icons::MESSAGES_SQUARE,
        }
    }

    /// Opens it from the page and from the menu.
    pub fn letter(self) -> char {
        match self {
            Self::Browser => 'B',
            Self::Terminal => 'T',
            Self::Files => 'F',
            Self::Changes => 'D',
            Self::Pull => 'P',
            Self::Links => 'L',
            Self::Pulls => 'R',
            Self::Issues => 'I',
            Self::Subagents => 'A',
            Self::Side => 'S',
        }
    }

    pub fn works(self, app: &App) -> bool {
        match self {
            Self::Changes => !app.review.lacks_repository(),
            Self::Pull => app.shown_pull().is_some() && app.project().is_some(),
            Self::Links => app.thread().is_some(),
            Self::Pulls | Self::Issues => app.project().is_some(),
            Self::Subagents => app.has_subagents(),
            Self::Side => app.can_ask_aside(),
            Self::Browser | Self::Terminal | Self::Files => true,
        }
    }

    pub fn why_not(self, texts: &'static Texts) -> Option<&'static str> {
        match self {
            Self::Changes => Some(texts.only_in_repositories),
            Self::Pull => Some(texts.no_pull_on_branch),
            Self::Pulls | Self::Issues => Some(texts.only_in_projects),
            Self::Subagents => Some(texts.no_subagents_here),
            Self::Links | Self::Side => Some(texts.after_first_message),
            Self::Browser | Self::Terminal | Self::Files => None,
        }
    }
}

impl App {
    fn surfaces(&self) -> Vec<Surface> {
        Surface::ALL.into_iter().filter(|it| it.works(self)).collect()
    }

    /// While nothing is typed, the page of a new tab hears its letters wherever the keyboard is.
    pub fn surface_letter(&mut self, key: &KeyEvent, tx: &mut Tx) -> bool {
        let on_page = self.beside() && self.panel.shown == Tab::New;
        let covered = self.page.is_some() || self.palette.is_some() || self.doubt.is_some();
        if !on_page || covered || tx.text_focused() || key.mods != rune::Mods::NONE {
            return false;
        }
        let Key::Text(typed) = &key.key else { return false };
        let meant = |it: &Surface| typed.eq_ignore_ascii_case(it.letter().encode_utf8(&mut [0; 4]));
        let Some(surface) = self.surfaces().into_iter().find(meant) else { return false };
        self.open_surface(surface, tx);
        true
    }

    /// The arrows go through what there is to open, and Enter opens it.
    pub(super) fn surface_key(&mut self, key: &KeyEvent, tx: &mut Tx) -> bool {
        if key.mods != rune::Mods::NONE {
            return false;
        }
        let all = self.surfaces();
        let at = self.strip.lit.and_then(|lit| all.iter().position(|it| *it == lit));
        let to = match &key.key {
            Key::Down | Key::Right => at.map_or(0, |it| (it + 1) % all.len()),
            Key::Up | Key::Left => (at.unwrap_or(0) + all.len() - 1) % all.len(),
            Key::Enter => {
                let Some(surface) = self.strip.lit else { return false };
                self.open_surface(surface, tx);
                return true;
            }
            _ => return false,
        };
        self.strip.lit = all.get(to).copied();
        true
    }
}
