//! Where the user is in a conversation, so that it opens there again.

use std::collections::HashMap;

use crate::Chat;
use crate::rows::Row;

/// The list that says where one is, see [`rune::Tx::read_anchor`].
pub const ROWS: &str = "transcript/rows";
/// The room above the user's message where a thread opens at it.
const ABOVE: f32 = 16.0;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bookmark {
    /// The end was out of sight.
    pub away: bool,
    /// The first row in sight, and how far it was from the top.
    pub row: Option<(String, f32)>,
    toggled: HashMap<String, bool>,
}

impl Chat {
    pub fn bookmark(&self) -> Option<Bookmark> {
        self.thread().map(|_| Bookmark { away: self.far, row: None, toggled: self.toggled.clone() })
    }

    /// Opens where the user was, or else, if it is to be, at the user's last message.
    pub fn begin_at(&mut self, before: Option<Bookmark>, at_mine: bool) {
        let before = before.unwrap_or_default();
        if !before.toggled.is_empty() {
            self.toggled.extend(before.toggled);
            self.arrange();
        }
        let mine = || {
            let mine = self.rows.iter().rfind(|it| matches!(it, Row::User(_))).filter(|_| at_mine);
            mine.map(|it| (it.key(), ABOVE))
        };
        self.begins = if before.away { before.row } else { mine() };
    }
}
