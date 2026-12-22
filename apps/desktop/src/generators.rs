//! Services that only write short texts, and what the user does with them in the settings.

use crucible_proto::{
    Account, Call, Failure, Generator, GeneratorKind, KNOWN_GENERATORS, SecretReference, WritingNow,
};
use rune::{TextEdit, Tx};
use rune_kit::MenuState;

use crate::app::App;
use crate::picker::Wish;

/// The field for the key, where one begins, and the one for the address where that is not known.
pub const KEY: &str = "generator-key";
/// Where the key is read from.
pub const PLACE: &str = "generator-key-place";
pub const URL: &str = "generator-url";

#[derive(Default)]
pub struct Generators {
    /// As what they are when it comes to choosing a model.
    pub accounts: Vec<Account>,
    pub form: Option<Form>,
    pub listed: Option<Listed>,
    /// The one the user is asked about before it goes.
    pub removing: Option<String>,
    pub menu: Option<(String, MenuState)>,
    asked: u64,
}

/// One that is being set up, or changed.
pub struct Form {
    /// Empty until it is kept.
    pub id: String,
    /// As it was when this was opened, if it was there then.
    pub before: Option<Generator>,
    /// Which of [`KNOWN_GENERATORS`] it is, or one more for any other.
    pub known: usize,
    pub url: TextEdit,
    pub key: TextEdit,
    /// The account of a password manager that has the key instead, and where it lies there.
    pub store: Option<String>,
    pub place: TextEdit,
    pub name: TextEdit,
    /// It is kept, and what it is used for comes now.
    pub kept: bool,
    asked: Option<u64>,
    /// What went wrong with what was written then.
    problem: Option<(Generator, Failure)>,
    pub trials: Vec<Trial>,
}

/// Whether a model answers.
pub struct Trial {
    pub account: String,
    pub model: String,
    asked: u64,
    /// `None` until it did, or did not.
    pub answer: Option<Result<(), Failure>>,
}

/// The models of one of them, in a dialog.
pub struct Listed {
    pub id: String,
    pub search: TextEdit,
    asked: Option<u64>,
    pub problem: Option<Failure>,
}

impl Listed {
    pub fn is_busy(&self) -> bool {
        self.asked.is_some()
    }
}

impl Form {
    pub fn new() -> Self {
        Self {
            id: String::new(),
            before: None,
            known: 0,
            url: TextEdit::default(),
            key: TextEdit::default(),
            store: None,
            place: TextEdit::default(),
            name: TextEdit::default(),
            kept: false,
            asked: None,
            problem: None,
            trials: Vec::new(),
        }
    }

    pub fn is_busy(&self) -> bool {
        self.asked.is_some()
    }

    /// Those everybody knows have their address, so only the others are asked for it.
    pub fn wants_url(&self) -> bool {
        match &self.before {
            Some(before) => !KNOWN_GENERATORS.iter().any(|it| it.0 == before.brand()),
            None => self.known == KNOWN_GENERATORS.len(),
        }
    }

    /// What went wrong, until something else is written.
    pub fn problem(&self) -> Option<&Failure> {
        self.problem.as_ref().filter(|it| it.0 == self.written()).map(|it| &it.1)
    }

    pub fn refuse(&mut self, failure: Failure) {
        self.problem = Some((self.written(), failure));
    }

    pub fn wants_key(&self) -> bool {
        self.before.is_none() && self.known < KNOWN_GENERATORS.len()
    }

    pub fn key_from(&self) -> Option<SecretReference> {
        let path = self.place.text.trim().to_owned();
        self.store.clone().map(|store| SecretReference { store, path })
    }

    pub fn misplaced(&self) -> bool {
        self.key_from().is_some_and(|it| !it.path.is_empty() && !it.is_fine())
    }

    /// What there is so far.
    pub fn written(&self) -> Generator {
        let said = |it: &TextEdit| it.text.trim().to_owned();
        let known = KNOWN_GENERATORS.get(self.known);
        let (kind, url) = match (&self.before, known) {
            (Some(before), _) if self.wants_url() => (before.kind, said(&self.url)),
            (Some(before), _) => (before.kind, before.url.clone()),
            (None, Some(known)) => (known.2, known.3.to_owned()),
            (None, None) => (GeneratorKind::OpenAi, said(&self.url)),
        };
        let off = self.before.as_ref().is_some_and(|it| it.off);
        Generator {
            id: self.id.clone(),
            kind,
            url,
            off,
            name: said(&self.name),
            key: if self.store.is_some() { String::new() } else { said(&self.key) },
            key_from: self.key_from(),
            ..Generator::default()
        }
    }

    pub fn can_connect(&self) -> bool {
        let written = self.written();
        let begins = |it: &str| written.url.strip_prefix(it).is_some_and(|rest| !rest.is_empty());
        let address = begins("http://") || begins("https://");
        let key = match &written.key_from {
            Some(from) => from.is_fine(),
            None => !(self.wants_key() && written.key.is_empty()),
        };
        !self.is_busy() && address && key
    }

    pub fn trial(&self, account: &str, model: &str) -> Option<&Trial> {
        self.trials.iter().find(|it| it.account == account && it.model == model)
    }
}

impl App {
    fn ask_generators(&mut self, call: Call) -> Option<u64> {
        let link = self.link.as_ref()?;
        self.generators.asked += 1;
        link.generators(self.generators.asked, call);
        Some(self.generators.asked)
    }

    pub fn generator(&self, id: &str) -> Option<&Generator> {
        self.writing.as_ref()?.generators.iter().find(|it| it.id == id)
    }

    pub fn generators_said(&mut self, number: u64, answer: Result<Option<Box<WritingNow>>, Failure>) {
        let answer = answer.map(|now| {
            if let Some(now) = now {
                let new = now.generators.iter().find(|it| self.generator(&it.id).is_none());
                let new = new.map(|it| it.id.clone());
                self.writing_known(*now);
                return new;
            }
            None
        });
        let Generators { form, listed, .. } = &mut self.generators;
        if let Some(form) = form {
            if form.asked == Some(number) {
                form.asked = None;
                match answer {
                    Ok(new) => {
                        if form.id.is_empty() {
                            form.id = new.unwrap_or_default();
                        }
                        (form.kept, form.problem) = (true, None);
                    }
                    Err(failure) => form.refuse(failure),
                }
                return;
            }
            if let Some(trial) = form.trials.iter_mut().find(|it| it.asked == number) {
                trial.answer = Some(answer.map(|_| ()));
                return;
            }
        }
        match listed.as_mut().filter(|it| it.asked == Some(number)) {
            Some(listed) => (listed.asked, listed.problem) = (None, answer.err()),
            None => self.problem = answer.err().or(self.problem.take()),
        }
    }

    pub fn add_generator(&mut self, tx: &mut Tx) {
        self.generators.form = Some(Form::new());
        tx.focus_when_shown(KEY, false);
    }

    pub fn choose_key_source(&mut self, store: Option<String>, tx: &mut Tx) {
        let Some(form) = self.generators.form.as_mut().filter(|it| !it.is_busy()) else { return };
        tx.focus_when_shown(if store.is_some() { PLACE } else { KEY }, false);
        form.store = store;
    }

    pub fn choose_service(&mut self, known: usize, tx: &mut Tx) {
        let Some(form) = self.generators.form.as_mut().filter(|it| !it.is_busy()) else { return };
        form.known = known;
        let place = if form.wants_url() { URL } else { KEY };
        tx.focus_when_shown(place, false);
    }

    pub fn edit_generator(&mut self, id: &str) {
        let Some(before) = self.generator(id).cloned() else { return };
        self.generators.form = Some(Form {
            id: before.id.clone(),
            url: TextEdit::new(before.url.clone()),
            name: TextEdit::new(before.name.clone()),
            place: TextEdit::new(before.key_from.as_ref().map(|it| it.path.clone()).unwrap_or_default()),
            store: before.key_from.as_ref().map(|it| it.store.clone()),
            before: Some(before),
            ..Form::new()
        });
    }

    /// A field of the form, for what is typed into it.
    pub fn generator_field(&mut self, of: fn(&mut Form) -> &mut TextEdit) -> &mut TextEdit {
        of(self.generators.form.get_or_insert_with(Form::new))
    }

    pub fn connect_generator(&mut self) {
        let Some(form) = self.generators.form.as_ref().filter(|it| it.can_connect()) else { return };
        let asked = self.ask_generators(Call::KeepGenerator { generator: form.written() });
        if let Some(form) = &mut self.generators.form {
            (form.asked, form.problem) = (asked, None);
        }
    }

    pub fn close_generator(&mut self) {
        self.generators.form = None;
    }

    /// Whether the model that is chosen for that can be asked something for next to nothing. Agents cannot, since they
    /// start a whole session.
    pub fn can_try(&self, wish: Wish) -> Option<(String, String)> {
        let writer = self.default_model(wish).or(self.writer(wish))?;
        self.generator(&writer.account).map(|_| (writer.account.clone(), writer.model.clone()))
    }

    pub fn try_generator(&mut self, wish: Wish) {
        let Some((account, model)) = self.can_try(wish) else { return };
        let call = Call::TryGenerator { generator: account.clone(), model: model.clone() };
        let Some(asked) = self.ask_generators(call) else { return };
        if let Some(form) = &mut self.generators.form {
            form.trials.retain(|it| (&it.account, &it.model) != (&account, &model));
            form.trials.push(Trial { account, model, asked, answer: None });
        }
    }

    pub fn switch_generator(&mut self, id: &str, on: bool) {
        self.ask_generators(Call::SwitchGenerator { generator: id.to_owned(), on });
    }

    pub fn remove_generator(&mut self) {
        if let Some(id) = self.generators.removing.take() {
            self.ask_generators(Call::RemoveGenerator { generator: id });
        }
    }

    pub fn list_generator(&mut self, id: &str) {
        let id = id.to_owned();
        self.generators.listed = Some(Listed { id, search: TextEdit::default(), asked: None, problem: None });
    }

    pub fn look_at_generator(&mut self) {
        let Some(listed) = self.generators.listed.as_ref().filter(|it| !it.is_busy()) else { return };
        let asked = self.ask_generators(Call::LookAtGenerator { generator: listed.id.clone() });
        if let Some(listed) = &mut self.generators.listed {
            (listed.asked, listed.problem) = (asked, None);
        }
    }
}
