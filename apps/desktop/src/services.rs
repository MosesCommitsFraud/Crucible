//! The tokens the user gives for servers of GitHub.

use crucible_proto::{Call, Failure, HostKey, SignedIn};
use rune::TextEdit;

use crate::app::App;
use crate::secrets::Source;

/// The server of GitHub everybody can use.
pub const GITHUB: &str = "github.com";

#[derive(Default)]
pub struct Services {
    /// Those there is a token for, once the daemon said it.
    pub list: Option<Vec<SignedIn>>,
    form: Option<Form>,
    /// What was sent is being tried.
    pub busy: bool,
    /// Why the token was not taken.
    pub wrong: Option<Failure>,
}

/// What the user writes for a token.
#[derive(Clone)]
pub struct Form {
    pub host: TextEdit,
    pub token: TextEdit,
    /// Where the token is read from instead.
    pub from: Source,
}

impl Services {
    pub fn signed(&self) -> impl Iterator<Item = &SignedIn> {
        self.list.iter().flatten()
    }

    fn first(&self) -> Form {
        // Only what can be read again without the user is of use without its token.
        let kept = self.signed().find(|it| it.host == GITHUB).and_then(|it| it.token_from.as_ref());
        Form { host: TextEdit::new(GITHUB), token: TextEdit::default(), from: Source::of(kept) }
    }

    pub fn form(&self) -> Form {
        self.form.clone().unwrap_or_else(|| self.first())
    }

    pub fn form_mut(&mut self) -> &mut Form {
        let first = self.first();
        self.form.get_or_insert(first)
    }
}

impl App {
    pub fn look_at_services(&self) {
        if let Some(link) = &self.link {
            link.services(Call::Services);
        }
    }

    /// `sent` says whether it is the answer to something that was changed.
    pub fn services_known(&mut self, sent: bool, answer: Result<Vec<SignedIn>, Failure>) {
        if sent {
            self.services.busy = false;
        }
        match answer {
            Ok(list) => {
                self.services.list = Some(list);
                // The list may be asked for while one types, so only a form that was sent is done.
                if sent {
                    (self.services.form, self.services.wrong) = (None, None);
                    self.ask_forges();
                }
            }
            Err(failure) if sent => self.services.wrong = Some(failure),
            Err(_) => {}
        }
    }

    /// Tries what was written into the form, and keeps it if the server takes it.
    pub fn sign_in_to_host(&mut self) {
        let form = self.services.form();
        let host = form.host.text.trim().to_owned();
        if host.is_empty() || !form.from.is_ready(&form.token) || self.services.busy {
            return;
        }
        let token_from = form.from.reference();
        let token = if token_from.is_some() { String::new() } else { form.token.text.trim().to_owned() };
        if let Some(link) = &self.link {
            link.services(Call::SignInTo { key: HostKey { host, token, token_from } });
            (self.services.busy, self.services.wrong) = (true, None);
        }
    }

    pub fn sign_out_of(&mut self, host: String) {
        if let Some(link) = &self.link {
            link.services(Call::SignOutOf { host });
            (self.services.busy, self.services.wrong) = (true, None);
        }
    }
}
