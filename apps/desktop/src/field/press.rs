//! The keys and presses that the field takes for itself.

use crucible_proto::ThreadId;
use rune::{Key, KeyEvent, TextEdit};

use super::{chips, keys};
use crate::app::App;

impl App {
    /// What is written, as the agent gets it.
    pub fn written_text(&self) -> String {
        chips::source(self.draft())
    }

    /// Puts another text into the field.
    pub fn rewrite(&mut self, text: impl Into<String>) {
        *self.draft_mut() = self.editing(text);
    }

    /// A text to go on writing, with chips for what is named in it.
    pub fn editing(&self, text: impl Into<String>) -> TextEdit {
        chips::edit(text, self.known_skills())
    }

    pub fn paste_text(&mut self, text: &str) -> bool {
        // An answer is given in plain words.
        if self.question().is_some() {
            return false;
        }
        let skills = self.known_skills().to_vec();
        chips::paste(self.draft_mut(), text, &skills)
    }

    /// The drafts as they are kept.
    pub fn draft_of(&self, thread: Option<ThreadId>) -> Option<String> {
        self.own_draft(thread).map(chips::source).filter(|it| !it.trim().is_empty())
    }

    /// What the keys do to Markdown. The rest is for the field.
    pub fn markdown_key(&mut self, key: &KeyEvent) -> bool {
        if !self.settings.rich_text {
            return false;
        }
        let mods = key.mods;
        let draft = self.draft_mut();
        if (mods.ctrl != mods.cmd) && !mods.alt {
            let mark = match (&key.key, mods.shift) {
                (Key::Command('b'), false) => "**",
                (Key::Command('i'), false) => "*",
                (Key::Command('e'), false) => "`",
                (Key::Command('s'), true) => "~~",
                _ => return false,
            };
            // Where there is nothing to mark, the window may have the key: the sidebar has the one for bold, too.
            if draft.text.is_empty() || mark == "**" && draft.selected().is_empty() {
                return false;
            }
            keys::style(draft, mark);
            return true;
        }
        if mods.ctrl || mods.cmd || mods.alt {
            return false;
        }
        match &key.key {
            Key::Enter if mods.shift || keys::keeps_enter(draft) => {
                keys::new_line(draft);
                true
            }
            Key::Tab => keys::tab(draft, mods.shift),
            Key::Backspace if !mods.shift => keys::backspace(draft),
            Key::Text(typed) => {
                keys::settle(draft);
                keys::pair(draft, typed)
            }
            _ => false,
        }
    }
}
