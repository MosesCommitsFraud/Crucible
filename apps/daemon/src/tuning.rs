//! How the user set up each account, and how often the programs of the agents are looked at. Secrets stay here: a
//! window only learns that there is one.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use crucible_agent::Setup;
use crucible_client::Profile;
use crucible_proto::{
    Account, AccountSetup, Failure, FailureKind, Idle, Model, Prices, ProjectId, Reason, SecretReference,
    Time, Upkeep, Variable,
};
use serde::{Deserialize, Serialize};

use crate::Providers;
use crate::secrets::{Known, Secrets};

const FILE: &str = "providers.json";

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    accounts: BTreeMap<String, AccountSetup>,
    /// What the agents' own logins are called instead. Accounts that were added have a name anyway.
    names: BTreeMap<String, String>,
    upkeep: Upkeep,
    prices: Prices,
}

pub struct Tuning {
    path: PathBuf,
    kept: Kept,
    /// When the programs were last begun to be looked at, and when that was over.
    begun: Instant,
    pub checked: Option<Time>,
    secrets: Secrets,
    /// What the providers of accounts with secrets from elsewhere were told last.
    last: BTreeMap<String, Setup>,
}

impl Tuning {
    /// Also tells the `providers` what they need of it.
    pub fn open(profile: &Profile, providers: &Providers, secrets: &Secrets) -> Result<Self> {
        let path = profile.data().join(FILE);
        let kept: Kept = match crate::private::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).context("providers.json cannot be read")?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Kept::default(),
            Err(error) => return Err(error).context("providers.json cannot be read"),
        };
        for (id, setup) in &kept.accounts {
            if let Some(provider) = providers.get(id) {
                provider.set_up(told(setup, secrets));
                let provider = provider.clone();
                // It was already looked at without this.
                std::thread::spawn(move || provider.check());
            }
        }
        let (secrets, last) = (secrets.clone(), BTreeMap::new());
        Ok(Self { path, kept, begun: Instant::now(), checked: None, secrets, last })
    }

    /// Whether nothing starts with it in `project`.
    pub fn off(&self, account: &str, project: Option<ProjectId>) -> bool {
        self.kept.accounts.get(account).is_some_and(|it| it.off_in(project))
    }

    /// Whether nothing starts with it anywhere.
    pub fn unused(&self, account: &str) -> bool {
        self.kept.accounts.get(account).is_some_and(AccountSetup::unused)
    }

    /// The secrets that accounts in use read from elsewhere.
    pub fn wanted(&self) -> Vec<SecretReference> {
        self.kept.accounts.values().filter(|it| !it.unused()).flat_map(references).cloned().collect()
    }

    /// What the providers need to know anew since more secrets were read.
    pub fn told_again(&mut self) -> Vec<(String, Setup)> {
        let reads = self.kept.accounts.iter().filter(|it| references(it.1).next().is_some());
        let now: BTreeMap<_, _> = reads.map(|(id, setup)| (id.clone(), told(setup, &self.secrets))).collect();
        let last = std::mem::replace(&mut self.last, now);
        let new = self.last.iter().filter(|(id, setup)| last.get(*id) != Some(setup));
        new.map(|(id, setup)| (id.clone(), setup.clone())).collect()
    }

    /// Why an account cannot start yet, if one of its secrets was not read.
    pub fn lacks(&self, account: &str) -> Option<String> {
        self.kept.accounts.get(account)?.variables.iter().find_map(|it| {
            let from = it.from.as_ref()?;
            let store = self.secrets.called(&from.store);
            match self.secrets.known(from) {
                Known::Is(_) => None,
                Known::Unread => Some(format!("{} is still being read from {store}", it.name)),
                Known::Refused => Some(format!(
                    "{} could not be read from {store}. Check its settings and that it is unlocked",
                    it.name
                )),
            }
        })
    }

    /// Takes away the variables that read from there.
    pub fn forget_secrets(&mut self, store: &str) -> Result<(), Failure> {
        let reads = |it: &Variable| it.from.as_ref().is_some_and(|it| it.store == store);
        if !self.kept.accounts.values().flat_map(|it| &it.variables).any(reads) {
            return Ok(());
        }
        self.change(|kept| {
            for setup in kept.accounts.values_mut() {
                setup.variables.retain(|it| !reads(it));
            }
        })
    }

    /// The account as a window sees it.
    pub fn dress(&self, account: Account) -> Account {
        let mut setup = self.kept.accounts.get(&account.id).cloned().unwrap_or_default();
        setup.variables.iter_mut().filter(|it| it.secret).for_each(|it| it.value.clear());
        let name = self.kept.names.get(&account.id).cloned().unwrap_or_else(|| account.name.clone());
        // All of them say it in these words.
        let mut models = account.models.clone();
        let own = setup.models.iter().filter(|own| models.iter().all(|it| it.id != own.id));
        let own: Vec<Model> = own.map(|it| Model { custom: true, ..it.clone() }).collect();
        models.extend(own);
        let problem = self.lacks(&account.id).filter(|_| !setup.unused());
        let account = Account { problem: problem.or(account.problem), ..account };
        let signed_out = account.problem.as_deref().is_some_and(|it| it.contains("is not signed in"));
        Account { name, signed_out, models, setup: Some(Box::new(setup)), ..account }
    }

    /// Returns what its provider needs to know, if that is something else now or it was switched.
    pub fn set(&mut self, account: &str, mut setup: AccountSetup) -> Result<Option<Setup>, Failure> {
        let known = self.kept.accounts.get(account).cloned().unwrap_or_default();
        for it in &mut setup.variables {
            it.name = it.name.trim().to_owned();
            let before = known.variables.iter().find(|known| known.secret && known.name == it.name);
            if it.from.is_some() {
                (it.secret, it.value) = (true, String::new());
            } else if let Some(before) = before.filter(|_| it.secret && it.value.is_empty()) {
                it.value.clone_from(&before.value);
            }
        }
        check(&setup)?;
        let now = told(&setup, &self.secrets);
        let elsewhere = !references(&setup).eq(references(&known));
        let new = elsewhere || now != told(&known, &self.secrets) || setup.unused() != known.unused();
        self.change(|kept| {
            if setup == AccountSetup::default() {
                kept.accounts.remove(account);
            } else {
                kept.accounts.insert(account.to_owned(), setup);
            }
        })?;
        Ok(new.then_some(now))
    }

    /// Calls the agent's own login differently, or as usual without a name.
    pub fn rename(&mut self, account: &str, name: &str) -> Result<(), Failure> {
        self.change(|kept| {
            if name.is_empty() {
                kept.names.remove(account);
            } else {
                kept.names.insert(account.to_owned(), name.to_owned());
            }
        })
    }

    pub fn forget(&mut self, account: &str) -> Result<(), Failure> {
        self.change(|kept| drop(kept.accounts.remove(account)))
    }

    /// The folder the user set for its settings.
    pub fn home(&self, account: &str) -> Option<PathBuf> {
        let home = self.kept.accounts.get(account)?.home.trim();
        (!home.is_empty()).then(|| crucible_agent::process::expanded(home))
    }

    /// When its idle conversations are summed up, if that is set for it alone.
    pub fn idle(&self, account: &str) -> Option<Idle> {
        self.kept.accounts.get(account)?.idle
    }

    pub fn upkeep(&self) -> Upkeep {
        self.kept.upkeep
    }

    pub fn set_upkeep(&mut self, upkeep: Upkeep) -> Result<(), Failure> {
        self.change(|kept| kept.upkeep = upkeep)
    }

    pub fn prices(&self) -> Prices {
        self.kept.prices.clone()
    }

    pub fn set_prices(&mut self, prices: Prices) -> Result<(), Failure> {
        crate::prices::check(&prices)?;
        self.change(|kept| kept.prices = prices)
    }

    pub fn begin(&mut self) {
        self.begun = Instant::now();
    }

    /// Whether the programs should be looked at again.
    pub fn due(&self) -> bool {
        let every = Duration::from_secs(self.kept.upkeep.every.into());
        !every.is_zero() && self.begun.elapsed() >= every
    }

    fn change(&mut self, change: impl FnOnce(&mut Kept)) -> Result<(), Failure> {
        let mut kept = self.kept.clone();
        change(&mut kept);
        let internal = |error: String| Failure::new(FailureKind::Internal, error);
        let bytes = serde_json::to_vec_pretty(&kept).map_err(|error| internal(error.to_string()))?;
        crate::private::write(&self.path, &bytes).map_err(|error| internal(error.to_string()))?;
        self.kept = kept;
        Ok(())
    }
}

/// Where Claude Code looks for how many tokens a conversation may take.
const WINDOW: &str = "CLAUDE_CODE_AUTO_COMPACT_WINDOW";

fn check(setup: &AccountSetup) -> Result<(), Failure> {
    let fine = |(at, it): (usize, &Variable)| {
        let own = setup.variables[..at].iter().all(|before| before.name != it.name);
        own && !it.name.is_empty()
            && !it.name.contains(|it: char| it == '=' || it == '\0' || it.is_whitespace())
            && !it.value.contains('\0')
            && it.from.as_ref().is_none_or(SecretReference::is_fine)
    };
    if !setup.variables.iter().enumerate().all(fine) {
        return Err(Reason::BadVariable.into());
    }
    if !setup.window_fits() {
        return Err(Reason::BadWindow.into());
    }
    let color = |it: &str| it.len() == 6 && it.bytes().all(|it| it.is_ascii_hexdigit());
    if !setup.color.is_empty() && !setup.color.strip_prefix('#').is_some_and(color) {
        return Err(Failure::new(FailureKind::Invalid, "a color is written like #2563eb"));
    }
    let named = |(at, it): (usize, &Model)| {
        let alone = setup.models[..at].iter().all(|before| before.id != it.id);
        let fine = !it.id.is_empty() && it.id.trim() == it.id && !it.id.contains(char::is_control);
        alone && fine && it.id.chars().count() <= 256
    };
    if !setup.models.iter().enumerate().all(named) {
        return Err(Failure::new(FailureKind::Invalid, "a model needs an id of its own"));
    }
    words(&setup.arguments).map(drop).ok_or(Reason::BadArguments.into())
}

fn references(setup: &AccountSetup) -> impl Iterator<Item = &SecretReference> {
    setup.variables.iter().filter_map(|it| it.from.as_ref())
}

/// Without the variables that were not read yet. Nothing starts with the account until then.
fn told(setup: &AccountSetup, secrets: &Secrets) -> Setup {
    let value = |it: &Variable| match &it.from {
        None => Some(it.value.clone()),
        Some(from) => match secrets.known(from) {
            Known::Is(secret) => Some(secret),
            Known::Unread | Known::Refused => None,
        },
    };
    let filled = |it: &str| Some(it.trim().to_owned()).filter(|it| !it.is_empty());
    let named = setup.variables.iter().filter_map(|it| Some((it.name.clone(), value(it)?)));
    // After the others, since the field says it more clearly.
    let window = filled(&setup.window).map(|it| (WINDOW.to_owned(), it));
    Setup {
        program: filled(&setup.program),
        home: filled(&setup.home).map(PathBuf::from),
        shadow: filled(&setup.shadow).map(PathBuf::from),
        arguments: words(&setup.arguments).unwrap_or_default(),
        variables: named.chain(window).collect(),
    }
}

/// The arguments as they are written in a terminal, or `None` if a quotation mark is not closed. A backslash is only
/// itself, because paths have them.
fn words(line: &str) -> Option<Vec<String>> {
    let (mut words, mut word, mut quote) = (Vec::new(), None::<String>, None);
    for it in line.chars() {
        match quote {
            Some(end) if it == end => quote = None,
            None if it == '"' || it == '\'' => {
                quote = Some(it);
                word.get_or_insert_default();
            }
            None if it.is_whitespace() => words.extend(word.take()),
            _ => word.get_or_insert_default().push(it),
        }
    }
    words.extend(word);
    quote.is_none().then_some(words)
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use crucible_agent::scripted::Scripted;
    use crucible_agent::{Events, Provider, Session, SessionSpec};

    use super::*;

    #[test]
    fn arguments_are_split_as_in_a_terminal() {
        let split = |line| words(line).unwrap();
        assert_eq!(split(r#" --a  "b c" --d='e "f"' C:\g ""  "#), ["--a", "b c", "--d=e \"f\"", r"C:\g", ""]);
        assert!(split("  ").is_empty());
        assert_eq!(words("--a 'b"), None);
    }

    /// Remembers how it was set up.
    #[derive(Default)]
    struct Told(Mutex<Option<Setup>>);

    impl Provider for Told {
        fn account(&self) -> Account {
            Scripted.account()
        }

        fn set_up(&self, setup: Setup) {
            *self.0.lock().unwrap() = Some(setup);
        }

        fn open(&self, spec: &SessionSpec, events: Events) -> Result<Box<dyn Session>> {
            Scripted.open(spec, events)
        }
    }

    #[test]
    fn a_secret_stays_here_and_is_still_there_after_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let profile = Profile::new(dir.path());
        let told = Arc::new(Told::default());
        let providers = Providers::from([("scripted".into(), told.clone() as Arc<dyn Provider>)]);
        let mut tuning = Tuning::open(&profile, &providers, &Secrets::open(&profile)).unwrap();
        assert!(told.0.lock().unwrap().is_none());

        let variable = |name: &str, value: &str, secret| Variable {
            name: name.into(),
            value: value.into(),
            secret,
            from: None,
        };
        let variables = vec![variable("KEY", "hush", true), variable("BASE", "url", false)];
        let setup = AccountSetup { program: " ~/x ".into(), variables, ..AccountSetup::default() };
        tuning.set("scripted", setup).unwrap();
        tuning.rename("scripted", "Mine").unwrap();
        let shown = tuning.dress(Scripted.account());
        assert!(!format!("{shown:?}").contains("hush"));
        assert_eq!((shown.name.as_str(), shown.off()), ("Mine", false));

        // What the window tells back keeps the secret.
        let setup = AccountSetup { off: true, ..*shown.setup.unwrap() };
        assert_eq!(
            tuning.set("scripted", setup).unwrap().unwrap().variables[0],
            ("KEY".into(), "hush".into())
        );
        let tuning = Tuning::open(&profile, &providers, &Secrets::open(&profile)).unwrap();
        assert!(tuning.off("scripted", None));
        let told = told.0.lock().unwrap().take().unwrap();
        assert_eq!(told.program.as_deref(), Some("~/x"));
        assert_eq!(told.variables, [("KEY", "hush"), ("BASE", "url")].map(|it| (it.0.into(), it.1.into())));
    }

    #[test]
    fn models_the_agent_does_not_name_are_offered_with_the_others() {
        let dir = tempfile::tempdir().unwrap();
        let mut tuning = Tuning::open(
            &Profile::new(dir.path()),
            &Providers::new(),
            &Secrets::open(&Profile::new(dir.path())),
        )
        .unwrap();
        let models = |ids: &[&str]| ids.iter().map(|it| Model::new(*it, *it)).collect::<Vec<_>>();
        let setup = |ids: &[&str]| AccountSetup { models: models(ids), ..AccountSetup::default() };
        // The agent needs not know, so its sessions go on.
        assert_eq!(tuning.set("a", setup(&["new", "known"])).unwrap(), None);
        let account = Account { id: "a".into(), models: models(&["known"]), ..Account::default() };
        let shown = tuning.dress(account).models;
        let shown: Vec<_> = shown.iter().map(|it| (it.id.as_str(), it.custom)).collect();
        assert_eq!(shown, [("known", false), ("new", true)]);
        for wrong in [&["", "a"][..], &["a", "a"], &["a\n"], &[" a"]] {
            assert!(tuning.set("a", setup(wrong)).is_err());
        }
    }

    #[test]
    fn a_project_can_say_something_else_than_the_rest() {
        let dir = tempfile::tempdir().unwrap();
        let mut tuning = Tuning::open(
            &Profile::new(dir.path()),
            &Providers::new(),
            &Secrets::open(&Profile::new(dir.path())),
        )
        .unwrap();
        let (one, other) = (ProjectId::new(), ProjectId::new());
        let setup = |off, on| AccountSetup { off, projects: [(one, on)].into(), ..AccountSetup::default() };
        tuning.set("a", setup(false, false)).unwrap();
        assert!(tuning.off("a", Some(one)) && !tuning.off("a", Some(other)) && !tuning.off("a", None));
        assert!(!tuning.unused("a"));
        // Somebody has to look after its program again, because it is used in one.
        tuning.set("a", AccountSetup { off: true, ..AccountSetup::default() }).unwrap();
        assert!(tuning.unused("a"));
        assert!(tuning.set("a", setup(true, true)).unwrap().is_some());
        assert!(!tuning.off("a", Some(one)) && tuning.off("a", None) && !tuning.unused("a"));
    }

    #[tokio::test]
    async fn a_secret_from_elsewhere_is_told_once_it_was_read() {
        let dir = tempfile::tempdir().unwrap();
        let (secrets, _) = crate::secrets::tests::stand_in(dir.path());
        let mut tuning = Tuning::open(&Profile::new(dir.path()), &Providers::new(), &secrets).unwrap();
        let from = |path| Some(crate::secrets::tests::at(path));
        let variable = |path| Variable { name: "KEY".into(), from: from(path), ..Variable::default() };
        let setup = |path| AccountSetup { variables: vec![variable(path)], ..AccountSetup::default() };
        let told = tuning.set("a", setup("key")).unwrap().unwrap();
        assert!(
            told.variables.is_empty() && tuning.lacks("a").unwrap().contains("still being read from Work")
        );
        secrets.read(&tuning.wanted()).await;
        assert!(tuning.lacks("a").is_none());
        let [(account, told)] = &tuning.told_again()[..] else { panic!("one account") };
        assert_eq!((account.as_str(), told.variables.clone()), ("a", vec![("KEY".into(), "s3cret".into())]));
        assert!(tuning.told_again().is_empty(), "it knows that already");
        let shown = tuning.dress(Account { id: "a".into(), ..Account::default() });
        let shown = &shown.setup.unwrap().variables[0];
        assert!(shown.value.is_empty() && shown.secret && shown.from == from("key"));
        // The secret itself is written nowhere.
        assert!(
            !std::fs::read_to_string(dir.path().join("data").join(FILE))
                .unwrap_or_default()
                .contains("s3cret")
        );

        assert!(tuning.set("a", setup("locked")).unwrap().is_some());
        secrets.read(&tuning.wanted()).await;
        let shown = tuning.dress(Account { id: "a".into(), ..Account::default() });
        assert!(shown.problem.unwrap().contains("could not be read from Work"));
        assert!(tuning.set("a", setup("{{x}}")).is_err());
        tuning.forget_secrets("work").unwrap();
        assert!(tuning.wanted().is_empty() && tuning.lacks("a").is_none());
    }

    #[test]
    fn what_no_program_could_take_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let mut tuning = Tuning::open(
            &Profile::new(dir.path()),
            &Providers::new(),
            &Secrets::open(&Profile::new(dir.path())),
        )
        .unwrap();
        for names in [vec![""], vec!["A=B"], vec!["A", "A"], vec!["A B"]] {
            let variables = names.into_iter().map(|it| Variable { name: it.into(), ..Variable::default() });
            let setup = AccountSetup { variables: variables.collect(), ..AccountSetup::default() };
            assert_eq!(tuning.set("a", setup).unwrap_err().reason, Some(Reason::BadVariable));
        }
        for (window, fits) in
            [("", true), ("300000", true), ("99999", false), ("+200000", false), ("many", false)]
        {
            let setup = AccountSetup { window: window.into(), ..AccountSetup::default() };
            assert_eq!(check(&setup).is_ok(), fits, "{window}");
        }
        let setup = AccountSetup { window: "300000".into(), ..AccountSetup::default() };
        assert_eq!(told(&setup, &tuning.secrets).variables, [(WINDOW.to_owned(), "300000".to_owned())]);
        let setup = AccountSetup { arguments: "\"".into(), ..AccountSetup::default() };
        assert_eq!(tuning.set("a", setup).unwrap_err().reason, Some(Reason::BadArguments));
    }

    #[test]
    fn programs_are_only_looked_at_by_itself_if_wanted() {
        let dir = tempfile::tempdir().unwrap();
        let mut tuning = Tuning::open(
            &Profile::new(dir.path()),
            &Providers::new(),
            &Secrets::open(&Profile::new(dir.path())),
        )
        .unwrap();
        assert!(!tuning.due());
        tuning.begun = Instant::now().checked_sub(Duration::from_secs(301)).unwrap();
        assert!(tuning.due());
        tuning.set_upkeep(Upkeep { every: 0, ..Upkeep::default() }).unwrap();
        assert!(!tuning.due());
    }
}
