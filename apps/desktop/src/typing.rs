//! Where the keyboard goes when nothing has it: into the message, so that one can write without clicking there first.

use rune::{ClipboardContent, Key, KeyEvent, Tx};

use crate::app::App;

impl App {
    /// Once a thread was opened: into its message, or back into its terminal if the user left it from there.
    pub fn enter_thread(&mut self, tx: &mut Tx) {
        if !std::mem::take(&mut self.entered) || self.list.renaming.is_some() {
            return;
        }
        let shown = self.shows_terminal() || self.beside();
        let typed = self.open.and_then(|it| self.typed_in.remove(&it)).filter(|_| shown);
        match typed.filter(|it| self.rack().is_some_and(|rack| rack.of(*it).is_some())) {
            Some(terminal) => self.type_in(terminal, tx),
            None => self.write(tx),
        }
    }

    /// Before another thread comes, from where one may want to go on in this one.
    pub fn leave_terminal(&mut self) {
        if let Some((thread, terminal)) = self.open.zip(self.seen.focused()) {
            self.typed_in.insert(thread, terminal);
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
