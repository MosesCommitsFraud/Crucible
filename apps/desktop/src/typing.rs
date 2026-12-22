//! Where the keyboard goes when nothing has it: into the message, so that one can write without clicking there first.

use std::time::Duration;

use crucible_proto::TerminalId;
use rune::{ClipboardContent, Key, KeyEvent, Tx};

use crate::app::App;
use crate::terminals::Spot;

impl App {
    /// Once a thread was opened: into its message, or back into its terminal if the user typed there last. The same
    /// if the panel at the right went away with the keyboard.
    pub fn enter_thread(&mut self, tx: &mut Tx) {
        let (entered, left) = (std::mem::take(&mut self.entered), std::mem::take(&mut self.panel_left));
        let lost = left && (tx.focused_path().is_none() || tx.focus_within("panel"));
        if !entered && !lost || self.list.renaming.is_some() || self.covered() {
            return;
        }
        let typed = self.open.and_then(|it| self.typed_in.get(&it).copied());
        match typed.filter(|it| self.stands(*it)) {
            Some(terminal) => self.type_in(terminal, tx),
            None => self.write(tx),
        }
    }

    /// Whether this terminal is on screen.
    fn stands(&self, terminal: TerminalId) -> bool {
        let Some(rack) = self.rack() else { return false };
        let beside = || rack.groups(Spot::Beside).iter().any(|it| it.ids.contains(&terminal));
        rack.of(terminal).is_some() && if beside() { self.beside() } else { rack.open }
    }

    /// A press on something else takes the keyboard away before anything comes of it, so this is kept all along.
    pub fn note_typing(&mut self, tx: &mut Tx) {
        let area = self.areas().into_iter().find(|it| tx.focus_within(it));
        if let (Some(path), Some(area)) = (tx.focused_path(), area) {
            if self.last_in.get(area).is_none_or(|it| it != path) {
                self.last_in.insert(area, path.to_owned());
            }
            self.returning = self.returning.filter(|it| it.0 != area);
        }
        // What had it is gone, so whatever comes first in that part gets it.
        if let Some((area, rest)) = self.returning {
            self.returning = rest.checked_sub(1).map(|rest| (area, rest));
            match self.returning {
                Some(_) => tx.wake_after(Duration::from_millis(16)),
                None => tx.focus_next_in(area, true),
            }
        }
        let Some(thread) = self.open else { return };
        if let Some(terminal) = self.seen.focused() {
            self.typed_in.insert(thread, terminal);
        } else if self.draft().focused {
            self.typed_in.remove(&thread);
        }
    }

    /// Whether what is typed belongs to nothing that is shown.
    fn is_idle(&self, tx: &Tx) -> bool {
        let above =
            self.covered() || self.doubt.is_some() || self.picker.is_some() || self.enlarged.is_some();
        !above && tx.focused().is_none() && !tx.text_focused() && !self.in_terminal() && !self.panel_alone()
    }

    fn panel_alone(&self) -> bool {
        self.beside() && self.panel.maximized
    }

    /// A letter that nothing else took goes to the end of the message.
    pub fn type_on(&mut self, key: &KeyEvent, tx: &mut Tx) -> bool {
        let Key::Text(typed) = &key.key else { return false };
        let mods = key.mods;
        if mods.ctrl || mods.cmd || mods.alt || mods.logo || !self.is_idle(tx) {
            return false;
        }
        let draft = self.draft_mut();
        draft.set_caret(draft.text.len());
        draft.insert(typed);
        self.write(tx);
        true
    }

    /// The same for what is pasted.
    pub fn paste_on(&mut self, content: &ClipboardContent, tx: &mut Tx) {
        if !self.is_idle(tx) {
            return;
        }
        let draft = self.draft_mut();
        draft.set_caret(draft.text.len());
        if !self.paste(content) {
            self.draft_mut().insert(content.text());
        }
        self.write(tx);
    }

    /// Who comes back to the window goes on writing, unless something was marked to be copied.
    pub fn come_back(&mut self, tx: &mut Tx) {
        if self.open.is_some() && !self.shows_terminal() && tx.text_selection().is_none() && self.is_idle(tx)
        {
            self.write(tx);
        }
    }
}
