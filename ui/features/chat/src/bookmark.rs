//! Where the user is in a conversation, so that it opens there again.

use std::collections::HashMap;

use crate::Chat;
use crate::rows::Row;

/// The list that says where one is, see [`rune::Tx::read_anchor`].
pub const ROWS: &str = "transcript/rows";
/// The room above the user's message where a thread opens at it.
const ABOVE: f32 = 16.0;

/// Where a thread opens.
#[derive(PartialEq)]
pub(crate) enum Begin {
    /// What scrolls may still be where the thread before was, so even the end has to be gone to.
    End,
    /// At a row, so far from the top.
    Row(String, f32),
    /// At the user's last message.
    Mine,
}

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
        let row = match &self.begins {
            // It did not come that far.
            Some(Begin::Row(key, at)) => Some((key.clone(), *at)),
            _ => None,
        };
        let away = self.far || row.is_some();
        self.thread().map(|_| Bookmark { away, row, toggled: self.toggled.clone() })
    }

    /// Opens where the user was, or else, if it is to be, at the user's last message.
    pub fn begin_at(&mut self, before: Option<Bookmark>, at_mine: bool) {
        let before = before.unwrap_or_default();
        if !before.toggled.is_empty() {
            self.toggled.extend(before.toggled);
            self.arrange();
        }
        self.at_end = false;
        self.begins = match before.row.filter(|_| before.away) {
            Some((key, at)) => Some(Begin::Row(key, at)),
            None if at_mine && !before.away => Some(Begin::Mine),
            None => Some(Begin::End),
        };
    }

    /// The row to begin with and how far from the top, once it is there.
    pub(crate) fn begins(&mut self) -> Option<(String, f32)> {
        let (row, whole) = match self.begins.as_ref()? {
            Begin::End => (None, true),
            Begin::Row(key, at) => {
                let there = self.is_whole() || self.rows.iter().any(|it| it.key() == *key);
                (there.then(|| (key.clone(), *at)), false)
            }
            Begin::Mine => {
                let mine = self.rows.iter().rfind(|it| matches!(it, Row::User(_)));
                (mine.map(|it| (it.key(), ABOVE)), self.is_whole())
            }
        };
        if row.is_some() || whole {
            self.begins = None;
        }
        row
    }

    /// Whether the row to begin with is still to come. Until then nothing is shown, or one would see the end first and
    /// then a jump.
    pub(crate) fn waits_to_begin(&self) -> bool {
        matches!(self.begins, Some(Begin::Row(..) | Begin::Mine)) && self.is_coming()
    }

    /// The end is out of sight, or in sight again.
    pub(crate) fn is_away(&mut self, far: bool) {
        self.far = far;
        if far {
            // The user went on by themselves and does not want to be taken elsewhere.
            self.begins = None;
        }
    }
}
