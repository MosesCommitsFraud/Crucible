//! Services for pull requests and issues that take a token of the user, and the tokens the user gives them.

use std::collections::{BTreeMap, BTreeSet};

use crucible_kit::Texts;
use crucible_proto::{Call, Failure, IssuePlace, Service, ServiceKey, SignedIn};
use rune::TextEdit;

use crate::app::App;
use crate::secrets::Source;

/// The server of GitHub everybody can use.
pub const GITHUB: &str = "github.com";

#[derive(Default)]
pub struct Services {
    /// Those there is a token for, once the daemon said it.
    pub list: Option<Vec<SignedIn>>,
    forms: BTreeMap<String, Form>,
    /// The services another account is being added to.
    pub adding: BTreeSet<&'static str>,
    /// The form whose token is being tried.
    pub busy: Option<String>,
    /// The form whose token was not taken, and why.
    pub wrong: Option<(String, Wrong)>,
    /// The teams and projects whose issues can be shown.
    pub places: Vec<IssuePlace>,
}

/// What the user writes for one token.
#[derive(Clone, Default)]
pub struct Form {
    pub site: TextEdit,
    pub user: TextEdit,
    pub token: TextEdit,
    /// Where the token is read from instead.
    pub from: Source,
}

pub enum Wrong {
    /// Something has to be written before the token, by its name.
    Missing(fn(&Texts) -> &'static str),
    Refused(Failure),
}

/// Which token a form is for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slot {
    pub service: Service,
    /// Tells several accounts of one service apart, empty for the first.
    pub id: String,
    /// The key of the form. One service can have several.
    pub form: String,
}

impl Slot {
    pub fn new(service: Service, id: &str) -> Self {
        let form = if id.is_empty() { word(service).to_owned() } else { format!("{}-{id}", word(service)) };
        Self { service, id: id.to_owned(), form }
    }

    /// Whether the token is of no use without the address of the account.
    fn needs_user(&self) -> bool {
        self.service == Service::Jira || self.form == BITBUCKET_API
    }
}

/// The form of Bitbucket for a token that belongs to an account.
pub const BITBUCKET_API: &str = "bitbucket-api";

fn word(service: Service) -> &'static str {
    match service {
        Service::Bitbucket => "bitbucket",
        Service::Linear => "linear",
        Service::Jira => "jira",
        Service::Github => "github",
    }
}

pub fn name(service: Service) -> &'static str {
    match service {
        Service::Bitbucket => "Bitbucket",
        Service::Linear => "Linear",
        Service::Jira => "Jira",
        Service::Github => "GitHub",
    }
}

impl Services {
    pub fn signed(&self, service: Service) -> impl Iterator<Item = &SignedIn> + Clone {
        self.list.iter().flatten().filter(move |it| it.service == service)
    }

    fn first(&self, form: &str) -> Form {
        let site = match form {
            "github" => GITHUB,
            _ => self
                .signed(Service::Jira)
                .find(|it| Slot::new(it.service, &it.id).form == form)
                .map_or("", |it| &it.site),
        };
        let own = |it: &&SignedIn| match it.service {
            Service::Github => form == "github" && it.id == GITHUB,
            Service::Bitbucket if !it.user.is_empty() => form == BITBUCKET_API,
            service => Slot::new(service, &it.id).form == form,
        };
        // Only what can be read again without the user is of use without its token.
        let kept = self.list.iter().flatten().find(own).filter(|it| it.token_from.is_some());
        Form {
            site: TextEdit::new(site),
            user: TextEdit::new(kept.map_or("", |it| &it.user)),
            from: Source::of(kept.and_then(|it| it.token_from.as_ref())),
            ..Form::default()
        }
    }

    pub fn form(&self, form: &str) -> Form {
        self.forms.get(form).cloned().unwrap_or_else(|| self.first(form))
    }

    pub fn form_mut(&mut self, form: &str) -> &mut Form {
        let first = self.first(form);
        self.forms.entry(form.to_owned()).or_insert(first)
    }

    /// The slot of the next account of a service.
    pub fn next(&self, service: Service) -> Slot {
        let taken = |id: &str| self.signed(service).any(|it| it.id == id);
        let id = (2..).map(|it: u32| it.to_string()).find(|it| !taken(it)).unwrap_or_default();
        Slot { service, id, form: format!("{}-new", word(service)) }
    }

    pub fn is_busy(&self) -> bool {
        self.busy.is_some()
    }
}

impl App {
    pub fn look_at_services(&self) {
        if let Some(link) = &self.link {
            link.services(Call::Services);
        }
        self.ask_for_all_places();
    }

    /// They are the same for every project.
    fn ask_for_all_places(&self) {
        if let (Some(link), Some(project)) = (&self.link, self.state.projects.keys().next()) {
            link.issue_places(*project);
        }
    }

    pub fn services_known(&mut self, answer: Result<Vec<SignedIn>, Failure>) {
        let form = self.services.busy.take();
        match answer {
            Ok(list) => {
                self.services.list = Some(list);
                // The list may be asked for while one types, so only the form that was sent is done.
                if let Some(form) = form {
                    self.services.forms.remove(&form);
                    self.services.adding.retain(|it| *it != form);
                    self.services.wrong = None;
                    self.ask_forges();
                }
                self.ask_for_places();
                self.ask_for_all_places();
            }
            Err(failure) => {
                self.services.wrong = form.map(|it| (it, Wrong::Refused(failure)));
            }
        }
    }

    /// Tries what was written into the form, and keeps it if the service takes it.
    pub fn sign_in_to(&mut self, slot: &Slot) {
        let form = self.services.form(&slot.form);
        let said = |it: &TextEdit| it.text.trim().to_owned();
        let (site, user, token) = (said(&form.site), said(&form.user), said(&form.token));
        let user = if slot.needs_user() { user } else { String::new() };
        let token_from = form.from.reference();
        if !form.from.is_ready(&form.token) || self.services.is_busy() {
            return;
        }
        let missing: Option<fn(&Texts) -> &'static str> = match slot.service {
            Service::Jira if site.is_empty() => Some(|texts| texts.jira_site),
            Service::Github if site.is_empty() => Some(|texts| texts.host_name),
            Service::Bitbucket if slot.needs_user() && user.is_empty() => Some(|texts| texts.atlassian_email),
            _ if slot.needs_user() && user.is_empty() => Some(|texts| texts.account_email),
            _ => None,
        };
        if let Some(missing) = missing {
            self.services.wrong = Some((slot.form.clone(), Wrong::Missing(missing)));
            return;
        }
        let token = if token_from.is_some() { String::new() } else { token };
        let key = ServiceKey { service: slot.service, id: slot.id.clone(), site, user, token, token_from };
        if let Some(link) = &self.link {
            link.services(Call::SignInTo { key });
            (self.services.busy, self.services.wrong) = (Some(slot.form.clone()), None);
        }
    }

    /// When the field is left. What the service refused once is not sent again before it is changed, and what is
    /// read from a password manager already is not read again.
    pub fn leave_token(&mut self, slot: &Slot) {
        let form = self.services.form(&slot.form);
        let place = form.from.reference();
        let own = |it: &SignedIn| it.service == slot.service && it.id == slot.id;
        let user = form.user.text.trim();
        let same = |it: &SignedIn| {
            own(it) && it.site == form.site.text.trim() && it.user == user && it.token_from == place
        };
        let kept = place.is_some() && self.services.list.iter().flatten().any(same);
        if !kept && self.services.wrong.as_ref().is_none_or(|it| it.0 != slot.form) {
            self.sign_in_to(slot);
        }
    }

    pub fn sign_out_of(&mut self, slot: &Slot) {
        if let Some(link) = &self.link {
            link.services(Call::SignOutOf { service: slot.service, account: slot.id.clone() });
            (self.services.busy, self.services.wrong) = (Some(slot.form.clone()), None);
        }
    }
}
