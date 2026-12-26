//! Keys that are found in what the user pastes into a message. They wait below it until the daemon keeps them, and
//! then the message names their files. Until then they are only in memory: no draft and no setting ever holds one.

mod adding;
mod menu;
mod view;

use std::collections::HashMap;

use crucible_kit::Texts;
use crucible_proto::{
    Call, Failure, FoundKey, KeptKey, SecretReference, ThreadId, is_key_name, kept_keys_in, keys_in,
};
use rune::{TextEdit, Tx};
use rune_kit::MenuState;

pub use adding::{Adding, dialog};
pub use menu::attach;
pub use view::{chips, secure};

use crate::app::App;
use crate::field::chips as field_chips;
use crate::others::Thing;
use crate::reason;
use crate::toasts::Tone;

/// The field with the name of the key whose card is open.
const NAME: &str = "pasted-key-name";

/// One that waits.
pub struct PastedKey {
    pub number: u64,
    pub name: String,
    /// What it is, or where it lies if it is read from a password manager.
    pub value: String,
    /// The line it stood in.
    line: String,
    from: Option<SecretReference>,
    /// Whether the daemon is asked to keep it.
    saving: bool,
    /// Whether it goes where the caret is, and not to the end.
    here: bool,
}

/// What is open about one of them.
pub struct Card {
    number: u64,
    name: TextEdit,
    seen: bool,
    /// Whether the user is asked if it may stand in the message after all.
    sure: bool,
}

#[derive(Default)]
pub struct Pasted {
    waiting: HashMap<Option<ThreadId>, Vec<PastedKey>>,
    last: u64,
    pub card: Option<Card>,
    pub adding: Option<Adding>,
    pub attaching: MenuState,
}

impl Pasted {
    pub fn put(&mut self, draft: Option<ThreadId>, found: FoundKey) {
        self.add(draft, found, None, false);
    }

    fn add(
        &mut self,
        draft: Option<ThreadId>,
        FoundKey { name, value, line }: FoundKey,
        from: Option<SecretReference>,
        here: bool,
    ) {
        self.last += 1;
        let key = PastedKey { number: self.last, name, value, line, from, saving: false, here };
        self.waiting.entry(draft).or_default().push(key);
    }

    pub fn of(&self, draft: Option<ThreadId>) -> &[PastedKey] {
        self.waiting.get(&draft).map(Vec::as_slice).unwrap_or_default()
    }

    fn find(&mut self, draft: Option<ThreadId>, number: u64) -> Option<&mut PastedKey> {
        self.waiting.get_mut(&draft)?.iter_mut().find(|it| it.number == number)
    }

    fn take(&mut self, draft: Option<ThreadId>, number: u64) -> Option<PastedKey> {
        let keys = self.waiting.get_mut(&draft)?;
        let at = keys.iter().position(|it| it.number == number)?;
        let key = keys.remove(at);
        self.waiting.retain(|_, it| !it.is_empty());
        self.card.take_if(|it| it.number == number);
        Some(key)
    }

    /// They belong to what was written with them, which goes into the field or out of it.
    pub fn shift(&mut self, from: Option<ThreadId>, to: Option<ThreadId>) {
        if let Some(keys) = self.waiting.remove(&from) {
            self.waiting.entry(to).or_default().extend(keys);
        }
    }

    pub fn forget(&mut self, draft: Option<ThreadId>) {
        self.waiting.remove(&draft);
    }
}

impl App {
    /// The keys that wait at what is being written. Nothing is sent before they are safe or gone.
    pub fn waiting_keys(&self) -> &[PastedKey] {
        // An answer to a question is plain words, and the message waits meanwhile.
        if self.question().is_some() { &[] } else { self.pasted.of(self.open) }
    }

    /// Why nothing can be sent yet.
    pub fn keys_block(&self, texts: &Texts) -> Option<&'static str> {
        match self.waiting_keys() {
            [] => None,
            keys if keys.iter().any(|it| self.is_named_twice(it)) => Some(texts.keys_named_twice),
            _ => Some(texts.keys_wait),
        }
    }

    /// The names that the message has for keys that are safe.
    fn kept_names(&self) -> Vec<String> {
        kept_keys_in(&self.written_text()).into_iter().map(|it| it.1.name).collect()
    }

    fn is_key_name_taken(&self, name: &str) -> bool {
        self.kept_names().iter().any(|it| it == name) || self.waiting_keys().iter().any(|it| it.name == name)
    }

    /// Whether another one before it has its name.
    fn is_named_twice(&self, key: &PastedKey) -> bool {
        let before = self.waiting_keys().iter().take_while(|it| it.number != key.number);
        before.into_iter().any(|it| it.name == key.name) || self.kept_names().contains(&key.name)
    }

    pub fn saves_keys(&self) -> bool {
        self.waiting_keys().iter().any(|it| it.saving)
    }

    /// Takes the keys out of what is pasted. Says whether there were any, and then the rest is written.
    pub fn offer_keys(&mut self, pasted: &str) -> bool {
        if !self.can_add_key() {
            return false;
        }
        let Some((keys, rest)) = keys_in(pasted) else { return false };
        // An agent may be waiting for just this one.
        if let [key] = keys.as_slice()
            && rest.trim().is_empty()
            && self.fill_wish(&key.value)
        {
            return true;
        }
        for key in keys {
            self.pasted.put(self.open, key);
        }
        if !self.paste_as_file(&rest) && !self.paste_text(&rest) {
            // It takes the place of what is chosen, also if nothing is left.
            self.draft_mut().insert(&rest);
        }
        true
    }

    pub fn open_key(&mut self, number: u64) {
        let name = self.pasted.find(self.open, number).map(|it| TextEdit::new(it.name.clone()));
        self.pasted.card = name.map(|name| Card { number, name, seen: false, sure: false });
    }

    /// Whether what is typed can be its name.
    fn renames_key(&self) -> bool {
        self.pasted.card.as_ref().is_some_and(|it| {
            let name = it.name.text.trim();
            is_key_name(name) && !self.is_key_name_taken(name)
        })
    }

    fn rename_key(&mut self) {
        if !self.renames_key() {
            return;
        }
        let Some((number, name)) =
            self.pasted.card.as_ref().map(|it| (it.number, it.name.text.trim().to_owned()))
        else {
            return;
        };
        if let Some(key) = self.pasted.find(self.open, number).filter(|it| !it.saving) {
            key.name = name;
        }
    }

    fn drop_key(&mut self, number: u64, tx: &mut Tx) {
        self.pasted.take(self.open, number);
        self.write(tx);
    }

    /// Writes it into the message after all.
    fn paste_plain_key(&mut self, number: u64, tx: &mut Tx) {
        if let Some(key) = self.pasted.take(self.open, number) {
            self.put_at_end(self.open, |edit| edit.insert(&key.line));
            self.write(tx);
        }
    }

    /// Takes the name away from the one that has it already.
    fn replace_key(&mut self, number: u64) {
        let Some(name) = self.pasted.find(self.open, number).map(|it| it.name.clone()) else { return };
        let kept = |id: &str| kept_keys_in(id).first().is_some_and(|it| it.1.name == name);
        let there = self.draft().pills().find(|it| kept(it.1)).map(|it| it.0.clone());
        if let Some(there) = there {
            let draft = self.draft_mut();
            draft.set_selection(there.start, there.end);
            draft.insert("");
            return;
        }
        let first = self.waiting_keys().iter().find(|it| it.name == name).map(|it| it.number);
        if let Some(first) = first.filter(|it| *it != number) {
            self.pasted.take(self.open, first);
        }
    }

    /// Has the daemon that the agent runs at keep all that wait.
    pub fn secure_keys(&mut self) {
        if self.waiting_keys().iter().any(|it| self.is_named_twice(it)) {
            return;
        }
        let (draft, place) = (self.open, self.project().map(Thing::Project));
        // As with an image, another one may be written by the time it is kept.
        let name = self.open.or(Some(self.writing_id()));
        let Some(link) = &self.link else { return };
        for key in self.pasted.waiting.get_mut(&draft).into_iter().flatten().filter(|it| !it.saving) {
            key.saving = true;
            let from = key.from.clone();
            let value = if from.is_some() { String::new() } else { key.value.clone() };
            link.keep_key(name, key.number, Call::KeepKey { key: value, from }, place);
        }
    }

    pub fn key_kept(&mut self, draft: Option<ThreadId>, number: u64, answer: Result<String, Failure>) {
        let draft = match self.attached_as(draft) {
            Ok(draft) => draft,
            Err(other) => Some(other.id),
        };
        let Some(key) = self.pasted.find(draft, number) else { return };
        key.saving = false;
        // Only what is read from elsewhere fails for a reason that the user can do something about.
        let read = key.from.is_some();
        let unsent = draft.filter(|it| !self.state.threads.contains_key(it));
        // Of one that was discarded it waits on, in case that is taken back.
        if unsent.is_some_and(|it| self.unsent_words(it).is_none()) {
            return;
        }
        match answer {
            Ok(file) => {
                let Some(key) = self.pasted.take(draft, number) else { return };
                let written = KeptKey { name: key.name, file }.written();
                let put = |edit: &mut TextEdit| {
                    let at = edit.range().1;
                    field_chips::put(edit, at..at, &written);
                    edit.insert(" ");
                };
                if let Some(words) = unsent.and_then(|it| self.unsent_key_kept(it)) {
                    let mut edit = TextEdit::new(std::mem::take(words));
                    edit.set_caret(edit.text.len());
                    apart(&mut edit);
                    put(&mut edit);
                    words.clone_from(&edit.text);
                    return self.save();
                }
                if key.here { self.put_apart(draft, put) } else { self.put_at_end(draft, put) }
            }
            Err(failure) => {
                let texts = self.texts(self.language.as_deref());
                let about = read.then(|| reason::said(&failure, texts));
                self.say(texts.keys_not_kept.to_owned(), about, Tone::Warning);
            }
        }
    }

    fn put_at_end(&mut self, draft: Option<ThreadId>, put: impl FnOnce(&mut TextEdit)) {
        let edit = self.any_draft(draft);
        edit.set_caret(edit.text.len());
        self.put_apart(draft, put);
    }

    /// With a space before it if none is there.
    fn put_apart(&mut self, draft: Option<ThreadId>, put: impl FnOnce(&mut TextEdit)) {
        let edit = self.any_draft(draft);
        apart(edit);
        put(edit);
    }

    fn any_draft(&mut self, draft: Option<ThreadId>) -> &mut TextEdit {
        self.drafts.entry(draft).or_insert_with(|| TextEdit::new(""))
    }
}

/// Puts a space before the caret if nothing is there that sets off what comes.
fn apart(edit: &mut TextEdit) {
    let at = edit.range().1;
    edit.set_caret(at);
    let before = edit.text[..at].chars().next_back();
    if before.is_some_and(|it| !it.is_whitespace()) {
        edit.insert(" ");
    }
}
