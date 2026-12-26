//! Writes what was typed as soon as the user rests, and never over what somebody else wrote.

use std::collections::BTreeMap;
use std::time::Duration;

use rune::{TextEdit, Tx};

use crate::{Browser, Edit, Save, Text, is_outside};

/// So long nothing may be typed before it is written.
const REST: f64 = 0.5;

impl Edit {
    /// Like [`Browser::saved`], for a file that is not shown any more. Whether nothing is left to save.
    pub fn written(&mut self, version: Option<&String>) -> bool {
        let sent = self.saving.take();
        let Some(version) = version else { return false };
        self.version.clone_from(version);
        sent.as_ref() == Some(&self.text)
    }
}

impl Browser {
    /// The user changed something in the open file.
    pub(crate) fn typed_now(&mut self, tx: &mut Tx) {
        self.typed = Some(tx.clock());
        tx.wake_after(Duration::from_secs_f64(REST));
    }

    /// How long until something should be written, if anything should.
    pub fn rest(&self, now: f64) -> Option<f64> {
        self.typed.map(|it| (it + REST - now).max(0.0))
    }

    /// Everything that should be written now, each only once.
    pub fn save(&mut self) -> Vec<Save> {
        // Whatever is still being written comes again after that.
        self.typed = self.typed.filter(|_| self.texts.values().any(|it| it.saving.is_some()));
        let mut all = Vec::new();
        for (path, page) in &mut self.texts {
            // The daemon would refuse it as well.
            if is_outside(path)
                || !page.changed()
                || page.saved.is_none()
                || page.newer.is_some()
                || page.saving.is_some()
            {
                continue;
            }
            let text = page.edit.text.clone();
            page.saving = Some(text.clone());
            let text = if page.crlf { text.replace('\n', "\r\n") } else { text };
            all.push(Save { path: path.clone(), text, version: page.version.clone() });
        }
        all
    }

    /// The daemon wrote a file and knows its version now, or could not. Either way, it has to be read again.
    pub fn saved(&mut self, path: &str, version: Option<&String>) {
        let Some(page) = self.texts.get_mut(path) else { return };
        let sent = page.saving.take();
        if let Some(version) = version {
            (page.saved, page.version) = (sent, version.clone());
        }
    }

    /// Decides between what is in the file and what is written here.
    pub(crate) fn settle(&mut self, mine: bool, tx: &mut Tx) {
        let Some(page) = self.open.as_ref().and_then(|it| self.texts.get_mut(it)) else { return };
        if let Some((text, version)) = page.newer.take() {
            if !mine {
                page.edit = TextEdit::new(text.clone());
            }
            (page.saved, page.version) = (Some(text), version);
        }
        self.look();
        self.typed_now(tx);
    }

    /// Everything that is not saved, or not known to be.
    pub fn edits(&self) -> BTreeMap<String, Edit> {
        let changed = self.texts.iter().filter(|it| it.1.changed() || it.1.saving.is_some());
        let edit = |it: &Text| Edit {
            text: it.edit.text.clone(),
            version: it.version.clone(),
            saving: it.saving.clone(),
        };
        changed.map(|(path, it)| (path.clone(), edit(it))).collect()
    }

    pub fn is_edited_at(&self, path: &str) -> bool {
        self.texts.get(path).is_some_and(Text::changed)
    }

    /// Whether something in any of them is not saved.
    pub fn is_edited(&self) -> bool {
        self.texts.values().any(Text::changed)
    }

    /// Takes up what was not saved before.
    pub fn set_edits(&mut self, edits: BTreeMap<String, Edit>) {
        let text = |it: Edit| Text {
            edit: TextEdit::new(it.text),
            version: it.version,
            saving: it.saving,
            ..Text::default()
        };
        self.texts = edits.into_iter().map(|(path, it)| (path, text(it))).collect();
    }
}
