//! Accounts of a password manager that settings read secrets from, and what the user does with them.

use std::collections::HashSet;

use crucible_kit::Texts;
use crucible_proto::{Call, Failure, SecretReference, SecretStore, SecretStoreChange};
use rune::{TextEdit, Tx};

use crate::app::App;

/// The first field of the dialog.
pub const NAME: &str = "secret-store-name";

#[derive(Default)]
pub struct Secrets {
    /// `None` until the daemon told of them.
    pub stores: Option<Vec<SecretStore>>,
    pub form: Option<Form>,
    /// The one the user is asked about before it goes.
    pub removing: Option<String>,
    /// Those whose account may be read on the screen.
    pub shown: HashSet<String>,
    /// How the last look at each of them went. `None` while it goes on.
    checks: Vec<(SecretReference, Option<Result<(), Failure>>)>,
}

/// One that is being added, or changed.
#[derive(Default)]
pub struct Form {
    /// As it was when this was opened, if it was there then.
    pub before: Option<SecretStore>,
    pub name: TextEdit,
    pub account: TextEdit,
    /// What is wrong is only said once somebody wanted to go on with it.
    pub tried: bool,
}

impl Form {
    fn written(&self) -> SecretStore {
        SecretStore {
            id: self.before.as_ref().map(|it| it.id.clone()).unwrap_or_default(),
            name: self.name.text.trim().to_owned(),
            account: self.account.text.trim().to_owned(),
        }
    }

    /// What is wrong with the name and with the account.
    fn wrong(&self, stores: &[SecretStore], texts: &Texts) -> [Option<&'static str>; 2] {
        let new = self.written();
        let id = SecretStore::id_for(&new.name);
        let taken = self.before.is_none() && stores.iter().any(|it| Some(&it.id) == id.as_ref());
        let name = match () {
            () if new.name.is_empty() => Some(texts.enter_name),
            () if id.is_none() && self.before.is_none() => Some(texts.name_needs_letter),
            () if taken => Some(texts.secret_store_exists),
            () if !new.has_name() => Some(texts.name_too_long),
            () => None,
        };
        let account = match () {
            () if new.account.is_empty() => Some(texts.enter_op_account),
            () if !new.has_account() => Some(texts.bad_op_account),
            () => None,
        };
        [name, account]
    }
}

impl Secrets {
    pub fn all(&self) -> &[SecretStore] {
        self.stores.as_deref().unwrap_or_default()
    }

    /// What the form has to complain about by now.
    pub fn problems(&self, form: &Form, texts: &Texts) -> [Option<&'static str>; 2] {
        if form.tried { form.wrong(self.all(), texts) } else { [None, None] }
    }

    pub fn checked(&self, of: &SecretReference) -> Option<&Option<Result<(), Failure>>> {
        self.checks.iter().find(|it| it.0 == *of).map(|it| &it.1)
    }
}

impl App {
    pub fn ask_secret_stores(&self) {
        if let Some(link) = &self.link {
            link.secrets(None);
        }
    }

    pub fn secret_stores_known(&mut self, answer: Result<Vec<SecretStore>, Failure>) {
        match answer {
            Ok(stores) => self.secrets.stores = Some(stores),
            Err(failure) => self.problem = Some(failure),
        }
    }

    pub fn add_secret_store(&mut self, tx: &mut Tx) {
        self.secrets.form = Some(Form::default());
        tx.focus_when_shown(NAME, false);
    }

    pub fn edit_secret_store(&mut self, id: &str) {
        let Some(before) = self.secrets.all().iter().find(|it| it.id == id).cloned() else { return };
        self.secrets.form = Some(Form {
            name: TextEdit::new(before.name.clone()),
            account: TextEdit::new(before.account.clone()),
            before: Some(before),
            tried: false,
        });
    }

    pub fn keep_secret_store(&mut self) {
        let Some(form) = &mut self.secrets.form else { return };
        form.tried = true;
        let new = form.written();
        let wrong = form.wrong(self.secrets.stores.as_deref().unwrap_or_default(), Texts::of(None));
        if wrong.iter().any(Option::is_some) {
            return;
        }
        self.secrets.form = None;
        if let Some(link) = &self.link {
            link.secrets(Some(SecretStoreChange::Keep(new)));
        }
    }

    pub fn remove_secret_store(&mut self) {
        if let Some((id, link)) = self.secrets.removing.take().zip(self.link.as_ref()) {
            link.secrets(Some(SecretStoreChange::Remove(id)));
        }
    }

    /// What reads from it, each by its name.
    pub fn secret_uses(&self, store: &str, texts: &Texts) -> Vec<String> {
        let reads = |it: &Option<SecretReference>| it.as_ref().is_some_and(|it| it.store == store);
        let variables = self.accounts.iter().flat_map(|account| {
            let setup = account.setup.iter().flat_map(|it| &it.variables);
            setup.filter(|it| reads(&it.from)).map(|it| format!("{} · {}", account.name, it.name))
        });
        let generators = self.writing.iter().flat_map(|it| &it.generators);
        let keys = generators.filter(|it| reads(&it.key_from));
        let keys = keys.map(|it| format!("{} · {}", it.called(), texts.generator_key));
        let token = |name: &str| format!("{name} · {}", texts.token);
        let services = self.services.list.iter().flatten().filter(|it| reads(&it.token_from));
        let services = services.map(|it| token(crate::services::name(it.service)));
        let quotas = self.spending.here.quotas.iter().filter(|it| reads(&it.token_from));
        let quotas = quotas.map(|it| token(crate::usage::quota_name(it)));
        let machines = self.hosts.known.get(&None).into_iter().flatten().map(|it| &it.machine);
        let machines = machines.filter(|it| it.reads(store));
        let machines = machines.map(|it| format!("{} · {}", it.name, texts.vnc_password));
        variables.chain(keys).chain(services).chain(quotas).chain(machines).collect()
    }

    /// Whether it can be read now.
    pub fn check_secret(&mut self, of: SecretReference) {
        let Some(link) = &self.link else { return };
        link.check_secret(of.clone());
        self.secrets.checks.retain(|it| it.0 != of);
        self.secrets.checks.push((of, None));
    }

    pub fn secret_checked(&mut self, of: &SecretReference, answer: Result<(), Failure>) {
        if let Some(check) = self.secrets.checks.iter_mut().find(|it| it.0 == *of) {
            check.1 = Some(answer);
        }
        // An account that waited for it can be used now.
        if let Some(link) = &self.link {
            link.accounts(Call::Accounts);
        }
    }
}

/// Where a secret comes from: the field beside it, or an account of a password manager.
#[derive(Clone, Default)]
pub struct Source {
    /// The id of the account, if it is not typed here.
    pub store: Option<String>,
    /// Where it lies there.
    pub place: TextEdit,
}

impl Source {
    pub fn of(from: Option<&SecretReference>) -> Self {
        let place = TextEdit::new(from.map(|it| it.path.clone()).unwrap_or_default());
        Self { store: from.map(|it| it.store.clone()), place }
    }

    pub fn reference(&self) -> Option<SecretReference> {
        let path = self.place.text.trim().to_owned();
        self.store.clone().map(|store| SecretReference { store, path })
    }

    pub fn misplaced(&self) -> bool {
        self.reference().is_some_and(|it| !it.path.is_empty() && !it.is_fine())
    }

    /// Whether there is something to use, be it `typed` or a place to read it from.
    pub fn is_ready(&self, typed: &TextEdit) -> bool {
        self.reference().map_or_else(|| !typed.text.trim().is_empty(), |it| it.is_fine())
    }
}
