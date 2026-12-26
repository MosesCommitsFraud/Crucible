//! What the user writes down about an account that is about to be added, step by step.

use crucible_proto::{ACP, Account, AccountSetup, AcpListed, AcpSource, Call, Failure, is_account_id};
use rune::{TextEdit, Tx};

use crate::app::App;
use crate::toasts::Tone;
use crate::usage::known_name;

/// Which one it is, who it is, and how it starts.
pub const LAST: usize = 2;
/// How the picker for its color names it. No account is called so.
pub const NEW: &str = "";

/// What it is an account of.
#[derive(Clone, Debug, PartialEq)]
pub enum What {
    /// An agent Crucible knows, by its provider.
    Known(String),
    /// One of the registry, which is here now.
    Listed(AcpListed),
    /// One of the registry, by the id that is typed.
    ById,
    /// A program of the user's own.
    Local,
}

impl What {
    pub fn provider(&self) -> &str {
        match self {
            Self::Known(it) => it,
            _ => ACP,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Search,
    Agent,
    Command,
    Method,
    Argument(usize),
    Label,
    Id,
    Program,
    Shadow,
    Arguments,
}

impl Field {
    pub fn key(self) -> String {
        format!("new-{self:?}").to_lowercase()
    }
}

pub struct Draft {
    pub step: usize,
    pub what: What,
    /// The agents that few use, and the registry.
    pub more: bool,
    search: TextEdit,
    /// What the registry has for that, once it said it.
    pub found: Option<Result<Vec<AcpListed>, Failure>>,
    /// Only the answer to the last question counts.
    asked: u64,
    /// The one that is being fetched.
    pub fetching: Option<String>,
    agent: TextEdit,
    command: TextEdit,
    method: TextEdit,
    pub words: Vec<TextEdit>,
    label: TextEdit,
    id: TextEdit,
    /// Somebody wrote the id, so it does not follow the label any more.
    own_id: bool,
    pub color: String,
    program: TextEdit,
    shadow: TextEdit,
    arguments: TextEdit,
    /// What is wrong is only said once somebody wanted to go on with it.
    pub tried: bool,
    /// Whether the daemon has not answered yet.
    pub asking: bool,
    pub failed: Option<Failure>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wrong {
    NoCommand,
    NoAgent,
    Name,
    NoId,
    LongId,
    Id,
    Taken,
}

impl Draft {
    pub fn new(what: What) -> Self {
        let empty = TextEdit::default;
        Self {
            step: 0,
            what,
            more: false,
            search: empty(),
            found: None,
            asked: 0,
            fetching: None,
            agent: empty(),
            command: empty(),
            method: empty(),
            words: Vec::new(),
            label: empty(),
            id: empty(),
            own_id: false,
            color: String::new(),
            program: empty(),
            shadow: empty(),
            arguments: empty(),
            tried: false,
            asking: false,
            failed: None,
        }
    }

    pub fn get(&self, field: Field) -> &TextEdit {
        match field {
            Field::Search => &self.search,
            Field::Agent => &self.agent,
            Field::Command => &self.command,
            Field::Method => &self.method,
            Field::Argument(at) => self.words.get(at).unwrap_or(&self.search),
            Field::Label => &self.label,
            Field::Id => &self.id,
            Field::Program => &self.program,
            Field::Shadow => &self.shadow,
            Field::Arguments => &self.arguments,
        }
    }

    fn get_mut(&mut self, field: Field) -> &mut TextEdit {
        match field {
            Field::Search => &mut self.search,
            Field::Agent => &mut self.agent,
            Field::Command => &mut self.command,
            Field::Method => &mut self.method,
            Field::Argument(at) => {
                if self.words.len() <= at {
                    self.words.resize_with(at + 1, TextEdit::default);
                }
                &mut self.words[at]
            }
            Field::Label => &mut self.label,
            Field::Id => &mut self.id,
            Field::Program => &mut self.program,
            Field::Shadow => &mut self.shadow,
            Field::Arguments => &mut self.arguments,
        }
    }

    fn said(&self, field: Field) -> String {
        self.get(field).text.trim().to_owned()
    }

    pub fn busy(&self) -> bool {
        self.asking || self.fetching.is_some()
    }

    /// What was chosen in the first step.
    pub fn chosen(&self, accounts: &[Account], local: &str) -> String {
        match &self.what {
            What::Known(provider) => usual(accounts, provider).to_owned(),
            What::Listed(it) => it.name.clone(),
            What::ById => self.said(Field::Agent),
            What::Local => local.to_owned(),
        }
    }

    /// The first thing that keeps this step from being over.
    pub fn wrong(&self, accounts: &[Account]) -> Option<Wrong> {
        let (label, id) = (self.said(Field::Label), self.said(Field::Id));
        match (self.step, &self.what) {
            (0, What::Local) if self.said(Field::Command).is_empty() => Some(Wrong::NoCommand),
            (0, What::ById) if self.said(Field::Agent).is_empty() => Some(Wrong::NoAgent),
            (1, _) if accounts.iter().any(|it| it.name == label) => Some(Wrong::Name),
            (1, _) if id.is_empty() => Some(Wrong::NoId),
            (1, _) if id.len() > 64 => Some(Wrong::LongId),
            (1, _) if !is_account_id(&id) => Some(Wrong::Id),
            (1, _) if id == ACP || accounts.iter().any(|it| it.id == id) => Some(Wrong::Taken),
            _ => None,
        }
    }

    /// The step after which it is added.
    pub fn last(&self) -> usize {
        if matches!(self.what, What::Known(_)) { LAST } else { 1 }
    }

    fn follow(&mut self, accounts: &[Account]) {
        if !self.own_id {
            self.id = TextEdit::new(suggested(self.what.provider(), &self.label.text, accounts));
        }
    }

    fn call(&self) -> Call {
        let acp = match &self.what {
            What::Known(_) => None,
            What::Listed(it) => Some(AcpSource::Registry { agent: it.id.clone(), method: None }),
            What::ById => Some(AcpSource::Registry {
                agent: self.said(Field::Agent),
                method: Some(self.said(Field::Method)).filter(|it| !it.is_empty()),
            }),
            What::Local => Some(AcpSource::Local {
                command: self.said(Field::Command),
                arguments: self.words.iter().map(|it| it.text.clone()).collect(),
            }),
        };
        // For one of the registry this takes the place of what would be fetched.
        let program = if self.what == What::ById { Field::Command } else { Field::Program };
        let setup = AccountSetup {
            program: self.said(program),
            shadow: self.said(Field::Shadow),
            arguments: self.said(Field::Arguments),
            color: self.color.clone(),
            ..AccountSetup::default()
        };
        Call::AddAccount {
            provider: self.what.provider().to_owned(),
            name: self.said(Field::Label),
            account: self.said(Field::Id),
            setup: (setup != AccountSetup::default()).then(|| Box::new(setup)),
            acp,
        }
    }
}

/// What the agent itself is called.
fn usual<'a>(accounts: &'a [Account], provider: &'a str) -> &'a str {
    accounts.iter().find(|it| it.id == provider).map_or(provider, |it| &it.name)
}

/// The first of them that is free, with a number from two on.
fn numbered(first: &str, between: &str, free: impl Fn(&str) -> bool) -> String {
    let more = (2..).map(|it| format!("{first}{between}{it}"));
    std::iter::once(first.to_owned()).chain(more).find(|it| free(it)).unwrap_or_default()
}

/// An id that says which agent it is and what the user calls it.
fn suggested(provider: &str, label: &str, accounts: &[Account]) -> String {
    let mut words = String::new();
    for it in label.to_lowercase().chars() {
        match it {
            it if it.is_ascii_alphanumeric() => words.push(it),
            _ if !words.is_empty() && !words.ends_with('_') => words.push('_'),
            _ => {}
        }
    }
    let words = words.trim_end_matches('_');
    let words = words.strip_prefix(provider).map_or(words, |it| it.trim_start_matches('_'));
    let first = match words {
        "" if provider == ACP => format!("{ACP}_custom"),
        "" => provider.to_owned(),
        _ => format!("{provider}_{}", words.chars().take(40).collect::<String>()),
    };
    numbered(&first, "_", |it| accounts.iter().all(|known| known.id != it))
}

impl App {
    /// The account that is written down now.
    pub fn new_account(&mut self) -> Option<&mut Draft> {
        self.agents.draft.as_mut()
    }

    pub fn choose_provider(&mut self, tx: &mut Tx) {
        let Some(first) = self.accounts.iter().find(|it| !it.own).map(|it| it.provider.clone()) else {
            return;
        };
        tx.focus_when_shown(format!("agent-{first}"), false);
        self.agents.draft = Some(Draft::new(What::Known(first)));
    }

    /// Shows the agents of the registry at once.
    pub fn browse_registry(&mut self, tx: &mut Tx) {
        self.choose_provider(tx);
        self.unfold_providers();
    }

    /// Shows what few need, or hides it. Only then is the registry asked for anything.
    pub fn unfold_providers(&mut self) {
        let Some(draft) = &mut self.agents.draft else { return };
        draft.more = !draft.more;
        if draft.more && !matches!(draft.found, Some(Ok(_))) {
            self.search_registry();
        }
    }

    pub fn draft_what(&mut self, what: What) {
        let Some(draft) = self.agents.draft.as_mut().filter(|it| !it.busy()) else { return };
        (draft.what, draft.tried, draft.failed) = (what, false, None);
        (draft.own_id, draft.label) = (false, TextEdit::default());
        // They are meant for the agent they were written for.
        (draft.program, draft.shadow, draft.arguments) = Default::default();
    }

    pub fn draft_field(&mut self, field: Field) -> &mut TextEdit {
        self.agents.draft.get_or_insert_with(|| Draft::new(What::Local)).get_mut(field)
    }

    /// Something was typed there.
    pub fn draft_typed(&mut self, field: Field) {
        match field {
            Field::Search => self.search_registry(),
            Field::Id | Field::Label => {
                if let Some(draft) = &mut self.agents.draft {
                    draft.own_id |= field == Field::Id;
                    draft.follow(&self.accounts);
                }
            }
            _ => {}
        }
    }

    /// From naming one oneself back to the list.
    pub fn search_again(&mut self) {
        let first = self.accounts.iter().find(|it| !it.own).map(|it| it.provider.clone());
        self.draft_what(What::Known(first.unwrap_or_default()));
    }

    pub fn add_argument(&mut self, tx: &mut Tx) {
        if let Some(draft) = &mut self.agents.draft {
            tx.focus_when_shown(Field::Argument(draft.words.len()).key(), false);
            draft.words.push(TextEdit::default());
        }
    }

    pub fn remove_argument(&mut self, at: usize) {
        if let Some(draft) = self.agents.draft.as_mut().filter(|it| at < it.words.len()) {
            draft.words.remove(at);
        }
    }

    pub fn search_registry(&mut self) {
        let Some((draft, link)) = self.agents.draft.as_mut().zip(self.link.as_ref()) else { return };
        draft.asked += 1;
        link.registry(draft.asked, Call::AcpAgents { query: draft.said(Field::Search) });
    }

    /// Fetches it, and goes on once it is here.
    pub fn fetch_agent(&mut self, id: &str) {
        let Some((draft, link)) = self.agents.draft.as_mut().zip(self.link.as_ref()) else { return };
        if draft.busy() {
            return;
        }
        draft.asked += 1;
        (draft.fetching, draft.failed) = (Some(id.to_owned()), None);
        link.registry(draft.asked, Call::FetchAcp { agent: id.to_owned() });
    }

    pub fn registry_said(&mut self, number: u64, answer: Result<Vec<AcpListed>, Failure>) {
        let Some(draft) = self.agents.draft.as_mut().filter(|it| it.asked == number) else { return };
        match (draft.fetching.take(), answer) {
            (None, answer) => draft.found = Some(answer),
            (Some(_), Err(failure)) => draft.failed = Some(failure),
            (Some(_), Ok(mut agents)) => {
                if let Some(agent) = agents.pop() {
                    draft.what = What::Listed(agent);
                    self.identify();
                }
            }
        }
    }

    /// The second step begins with a name and an id that can stay.
    pub fn identify(&mut self) {
        let accounts = &self.accounts;
        let Some(draft) = &mut self.agents.draft else { return };
        if draft.label.text.is_empty() {
            let first = match &draft.what {
                What::Local => LOCAL.to_owned(),
                _ => draft.chosen(accounts, LOCAL),
            };
            let free = |it: &str| accounts.iter().all(|known| known.name != it);
            draft.label = TextEdit::new(numbered(&first, " ", free));
        }
        draft.follow(accounts);
        (draft.step, draft.tried, draft.failed) = (1, false, None);
    }

    pub fn draft_back(&mut self, step: usize) {
        if let Some(draft) = self.agents.draft.as_mut().filter(|it| !it.busy()) {
            (draft.step, draft.tried, draft.failed) = (step, false, None);
        }
    }

    /// Goes to the next step, or adds it after the last.
    pub fn draft_on(&mut self, tx: &mut Tx) {
        let Some(draft) = self.agents.draft.as_mut().filter(|it| !it.busy()) else { return };
        draft.tried = true;
        if draft.wrong(&self.accounts).is_some() {
            return;
        }
        if draft.step == 0 {
            self.identify();
            tx.focus_when_shown(Field::Label.key(), false);
        } else if draft.step < draft.last() {
            (draft.step, draft.tried) = (draft.step + 1, false);
            tx.focus_when_shown(Field::Program.key(), false);
        } else if let Some(link) = &self.link {
            (draft.asking, draft.failed) = (true, None);
            link.add_account(draft.call());
        }
    }

    pub fn account_added(&mut self, answer: Result<Vec<Account>, Failure>) {
        let Some(draft) = self.agents.draft.as_mut().filter(|it| it.asking) else { return };
        match answer {
            Err(failure) => (draft.asking, draft.failed) = (false, Some(failure)),
            Ok(accounts) => {
                let id = draft.said(Field::Id);
                self.agents.draft = None;
                self.accounts_known(accounts);
                self.say_added(&id);
                // What is left to do stands on its page.
                self.list_account(&id);
                let known = self.accounts.iter().find(|it| it.id == id);
                if known
                    .is_some_and(|it| it.signs_in && !it.missing && (it.signed_out || it.problem.is_some()))
                {
                    self.sign_in(&id, false);
                }
            }
        }
    }
}

impl App {
    fn say_added(&mut self, id: &str) {
        let Some(account) = self.accounts.iter().find(|it| it.id == id) else { return };
        let provider = known_name(&account.provider).unwrap_or(&account.name);
        let texts = self.texts(self.language.as_deref());
        let about = texts.account_added_detail.replacen("{provider}", provider, 1).replacen("{name}", id, 1);
        self.say(texts.account_added.to_owned(), Some(about), Tone::Good);
    }
}

/// What a program of the user's own is called before it gets a name.
const LOCAL: &str = "Local ACP";

#[cfg(test)]
mod tests {
    use super::*;

    fn account(id: &str, name: &str) -> Account {
        Account { id: id.into(), name: name.into(), provider: id.into(), ..Account::default() }
    }

    #[test]
    fn an_id_follows_the_name_and_is_free() {
        let known = [account("codex", "Codex"), account("codex_work", "Work"), account("acp_sail", "Sail")];
        assert_eq!(suggested("codex", "Codex", &known), "codex_2");
        assert_eq!(suggested("codex", "Codex 2", &known), "codex_2");
        assert_eq!(suggested("codex", " Work! ", &known), "codex_work_2");
        assert_eq!(suggested("codex", "Äpfel & Birnen", &known), "codex_pfel_birnen");
        assert_eq!(suggested(ACP, "Sail", &known), "acp_sail_2");
        assert_eq!(suggested(ACP, "", &known), "acp_custom");
    }

    #[test]
    fn what_is_missing_or_taken_is_said_in_its_step() {
        let known = [account("codex", "Codex")];
        let mut draft = Draft::new(What::Local);
        assert_eq!(draft.wrong(&known), Some(Wrong::NoCommand));
        draft.command = TextEdit::new("sail");
        assert_eq!(draft.wrong(&known), None);
        draft.step = 1;
        let mut with = |label: &str, id: &str| {
            (draft.label, draft.id) = (TextEdit::new(label), TextEdit::new(id));
            draft.wrong(&known)
        };
        assert_eq!(with("Codex", "a"), Some(Wrong::Name));
        assert_eq!(with("Sail", ""), Some(Wrong::NoId));
        assert_eq!(with("Sail", "1a"), Some(Wrong::Id));
        assert_eq!(with("Sail", &"a".repeat(65)), Some(Wrong::LongId));
        assert_eq!((with("Sail", "codex"), with("Sail", "acp")), (Some(Wrong::Taken), Some(Wrong::Taken)));
        assert_eq!(with("Sail", "sail-1"), None);
        let Call::AddAccount { provider, setup: None, acp: Some(acp), .. } = draft.call() else { panic!() };
        assert_eq!(provider, ACP);
        assert_eq!(acp, AcpSource::Local { command: "sail".into(), arguments: Vec::new() });
    }
}
