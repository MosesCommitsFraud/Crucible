//! Earlier messages of the open thread come back into the empty field with the arrow keys, as in a shell.

use crucible_proto::{ItemKind, sender_of};
use rune::{Key, KeyEvent, TextEdit};

use crate::app::App;

impl App {
    /// The user's messages in the open thread, the newest first.
    fn said_before(&self) -> Vec<String> {
        let items =
            if self.open.is_some() && self.chat.thread() == self.open { self.chat.items() } else { &[] };
        items
            .iter()
            .rev()
            .filter_map(|it| match &it.kind {
                ItemKind::User { text, .. } if !text.trim().is_empty() && sender_of(text).is_none() => {
                    Some(text.clone())
                }
                _ => None,
            })
            .collect()
    }

    /// Up in an empty field, or in one that shows an earlier message as it was, goes one message further back. Down
    /// goes forward again, and after the newest the field is empty. Anything typed ends it.
    pub fn recall_key(&mut self, key: &KeyEvent) -> bool {
        if !matches!(key.key, Key::Up | Key::Down)
            || key.mods.shift
            || key.mods.alt
            || key.mods.cmd
            || key.mods.ctrl
        {
            return false;
        }
        let written = self.written_text();
        let at = match &self.recalled {
            Some((thread, at, shown)) if *thread == self.open && *shown == written => Some(*at),
            _ => None,
        };
        if at.is_none() && !written.is_empty() {
            self.recalled = None;
            return false;
        }
        let said = self.said_before();
        let next = match (key.key == Key::Up, at) {
            (true, None) => 0,
            (true, Some(at)) => at + 1,
            (false, Some(0)) => {
                self.recalled = None;
                *self.draft_mut() = TextEdit::new("");
                return true;
            }
            (false, Some(at)) => at - 1,
            (false, None) => return false,
        };
        let Some(text) = said.get(next) else { return at.is_some() };
        let mut edit = self.editing(text);
        edit.focused = self.draft().focused;
        *self.draft_mut() = edit;
        self.recalled = Some((self.open, next, text.clone()));
        true
    }
}
