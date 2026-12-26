//! Accounts the user added: more logins of the same provider, each with a folder in which the provider's own program
//! keeps it, and agents that are not known.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result};
use crucible_acp::{Added, Speaker};
use crucible_agent::{Login, Provider};
use crucible_client::Profile;
use crucible_proto::{ACP, AcpSource, Failure, FailureKind, ItemId, Reason, is_account_id};
use serde::{Deserialize, Serialize};

use crate::Providers;
use crate::registry::{Registry, Start};

const FILE: &str = "accounts.json";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Known {
    id: String,
    provider: String,
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    acp: Option<Acp>,
}

/// One to add. Without a name it is called like the first one of its provider, with a number.
#[derive(Default)]
pub struct New {
    pub provider: String,
    pub name: String,
    /// Made up if it is empty.
    pub id: String,
    pub acp: Option<Acp>,
}

/// An agent that is not known, and how it starts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Acp {
    source: AcpSource,
    start: Start,
}

impl Acp {
    pub async fn of(source: AcpSource, registry: &Registry, fetch: bool) -> Result<Self, Failure> {
        let start = match &source {
            AcpSource::Registry { agent, .. } => registry.start(agent, fetch).await?,
            AcpSource::Local { command, arguments } => {
                let command = command.trim();
                let name = Path::new(command).file_stem().ok_or(Reason::NoProgram)?;
                let program = crucible_agent::process::expanded(command);
                Start {
                    name: name.to_string_lossy().into_owned(),
                    program: program.to_string_lossy().into_owned(),
                    arguments: arguments.clone(),
                    ..Start::default()
                }
            }
        };
        Ok(Self { source, start })
    }

    fn provider(&self, id: &str, name: &str) -> Arc<dyn Provider> {
        let method = match &self.source {
            AcpSource::Registry { method, .. } => method.clone(),
            AcpSource::Local { .. } => None,
        };
        let added = Added {
            id: id.into(),
            name: name.into(),
            program: self.start.program.clone(),
            arguments: self.start.arguments.clone(),
            variables: self.start.variables.clone(),
            version: Some(self.start.version.clone()).filter(|it| !it.is_empty()),
            method,
        };
        Arc::new(Speaker::detect(added.kind()))
    }
}

pub struct Logins {
    /// The list of them.
    file: PathBuf,
    folders: PathBuf,
    known: Vec<Known>,
}

impl Logins {
    /// Adds those that are known already to `providers`.
    pub fn open(profile: &Profile, providers: &mut Providers) -> Result<Self> {
        let file = profile.data().join(FILE);
        let known: Vec<Known> = match std::fs::read(&file) {
            Ok(bytes) => serde_json::from_slice(&bytes).context("accounts.json cannot be read")?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(error) => return Err(error).context("accounts.json cannot be read"),
        };
        let logins = Self { file, folders: profile.accounts(), known };
        for known in &logins.known {
            if let Some(provider) = logins.provider(known, providers) {
                providers.insert(known.id.clone(), provider);
            }
        }
        Ok(logins)
    }

    fn provider(&self, known: &Known, providers: &Providers) -> Option<Arc<dyn Provider>> {
        if let Some(acp) = &known.acp {
            return Some(acp.provider(&known.id, &known.name));
        }
        let folder = self.folders.join(&known.id);
        let login = Login { id: known.id.clone(), name: known.name.clone(), folder };
        providers.get(&known.provider)?.another(login)
    }

    /// The agents of the registry that were added.
    pub fn agents(&self) -> Vec<String> {
        let agent = |it: &Known| match &it.acp.as_ref()?.source {
            AcpSource::Registry { agent, .. } => Some(agent.clone()),
            AcpSource::Local { .. } => None,
        };
        self.known.iter().filter_map(agent).collect()
    }

    /// Gives its id.
    pub fn add(&mut self, providers: &mut Providers, new: New) -> Result<String, Failure> {
        let provider = new.provider;
        let first = match &new.acp {
            Some(acp) => acp.start.name.clone(),
            None => providers.get(&provider).ok_or(Reason::NoAccount)?.account().name,
        };
        let name = match new.name.trim() {
            "" if free(providers, &first) => first,
            "" => (2..).map(|it| format!("{first} {it}")).find(|it| free(providers, it)).unwrap_or(first),
            name => name.to_owned(),
        };
        if !free(providers, &name) {
            return Err(taken());
        }
        let random = ItemId::new().to_string();
        // The end of an id is random, its start is the time.
        let id = match new.id.trim() {
            "" => format!("{provider}-{}", &random[random.len() - 12..]),
            id => id.to_owned(),
        };
        if !is_account_id(&id) || id == ACP || providers.contains_key(&id) {
            return Err(Reason::BadAccountId.into());
        }
        let known = Known { id, provider, name, acp: new.acp };
        let folder = self.folders.join(&known.id);
        // Its program is asked at once, and may insist on a folder that is there.
        std::fs::create_dir_all(&folder).map_err(failed)?;
        let Some(added) = self.provider(&known, providers) else {
            let _ = std::fs::remove_dir(&folder);
            return Err(Reason::NoAccount.into());
        };
        let id = known.id.clone();
        self.known.push(known);
        if let Err(failure) = self.save() {
            self.known.pop();
            return Err(failure);
        }
        providers.insert(id.clone(), added);
        Ok(id)
    }

    /// Only the name. Its folder, and so its login, stays the same.
    pub fn rename(&mut self, providers: &mut Providers, id: &str, name: &str) -> Result<(), Failure> {
        let at = self.known.iter().position(|it| it.id == id).ok_or(Reason::NoAccount)?;
        let name = name.trim();
        if name == self.known[at].name {
            return Ok(());
        }
        if name.is_empty() || !free(providers, name) {
            return Err(taken());
        }
        let before = std::mem::replace(&mut self.known[at].name, name.to_owned());
        if let Err(failure) = self.save() {
            self.known[at].name = before;
            return Err(failure);
        }
        if let Some(provider) = self.provider(&self.known[at], providers) {
            providers.insert(id.to_owned(), provider);
        }
        Ok(())
    }

    /// With everything its program has kept for it.
    pub fn remove(&mut self, providers: &mut Providers, id: &str) -> Result<(), Failure> {
        let at = self.known.iter().position(|it| it.id == id).ok_or(Reason::NoAccount)?;
        let known = self.known.remove(at);
        if let Err(failure) = self.save() {
            self.known.insert(at, known);
            return Err(failure);
        }
        providers.remove(id);
        let folder = self.folders.join(id);
        // There may be long conversations in it. A program that just ended may hold a file for a moment longer, and its
        // login must not stay for that.
        std::thread::spawn(move || {
            let mut left = 30;
            while let Err(error) = std::fs::remove_dir_all(&folder)
                && error.kind() != std::io::ErrorKind::NotFound
            {
                if left == 0 {
                    log::warn!("the folder of a removed account stays: {error}");
                    return;
                }
                left -= 1;
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        });
        Ok(())
    }

    /// Whole or not at all.
    fn save(&self) -> Result<(), Failure> {
        let text = serde_json::to_vec_pretty(&self.known).map_err(|it| failed(it.into()))?;
        let next = self.file.with_extension("json.new");
        std::fs::write(&next, text).and_then(|()| std::fs::rename(&next, &self.file)).map_err(failed)
    }
}

fn free(providers: &Providers, name: &str) -> bool {
    providers.values().all(|it| it.account().name != name)
}

pub fn taken() -> Failure {
    Failure::new(FailureKind::Invalid, "an account needs a name of its own")
}

#[expect(clippy::needless_pass_by_value, reason = "as map_err wants it")]
fn failed(error: std::io::Error) -> Failure {
    Failure::new(FailureKind::Internal, format!("could not keep the account: {error}"))
}

#[cfg(test)]
mod tests {
    use crucible_agent::scripted::Scripted;

    use super::*;

    fn new(provider: &str, name: &str) -> New {
        New { provider: provider.into(), name: name.into(), ..New::default() }
    }

    #[test]
    fn accounts_are_there_again_after_a_restart_until_they_are_removed() {
        let dir = tempfile::tempdir().unwrap();
        let profile = Profile::new(dir.path());
        let scripted = || Providers::from([("scripted".into(), Arc::new(Scripted) as Arc<dyn Provider>)]);
        let mut providers = scripted();
        let mut logins = Logins::open(&profile, &mut providers).unwrap();
        assert!(logins.add(&mut providers, new("scripted", "Scripted")).is_err());
        assert_eq!(
            logins.add(&mut providers, new("other", "Work")).unwrap_err().reason,
            Some(Reason::NoAccount)
        );
        logins.add(&mut providers, new("scripted", "Work")).unwrap();
        assert!(logins.add(&mut providers, new("scripted", "Work")).is_err());

        let mut providers = scripted();
        let mut logins = Logins::open(&profile, &mut providers).unwrap();
        let accounts: Vec<_> = providers.values().map(|it| it.account()).collect();
        assert_eq!(accounts.len(), 2);
        let work = accounts.iter().find(|it| it.own).unwrap();
        assert_eq!((work.name.as_str(), work.provider.as_str()), ("Work", "scripted"));
        assert!(profile.accounts().join(&work.id).is_dir());

        // Without a name it gets the next number, and any other later.
        logins.add(&mut providers, new("scripted", "")).unwrap();
        logins.add(&mut providers, new("scripted", " ")).unwrap();
        let of = |providers: &Providers, name: &str| {
            providers.values().map(|it| it.account()).find(|it| it.name == name).map(|it| it.id)
        };
        let third = of(&providers, "Scripted 3").unwrap();
        for name in ["", "Work", "Scripted"] {
            assert!(logins.rename(&mut providers, &third, name).is_err(), "{name:?}");
        }
        assert!(logins.rename(&mut providers, "scripted", "Mine").is_err());
        logins.rename(&mut providers, &third, " Home ").unwrap();
        assert_eq!(of(&providers, "Home"), Some(third.clone()));
        let second = of(&providers, "Scripted 2").unwrap();
        for id in [second, third] {
            logins.remove(&mut providers, &id).unwrap();
        }

        assert!(logins.remove(&mut providers, "scripted").is_err(), "that one is not Crucible's");
        logins.remove(&mut providers, &work.id).unwrap();
        assert_eq!(providers.len(), 1);
        let mut providers = scripted();
        Logins::open(&profile, &mut providers).unwrap();
        assert_eq!(providers.len(), 1);
    }

    #[tokio::test]
    async fn an_agent_that_is_not_known_is_kept_with_how_it_starts() {
        let dir = tempfile::tempdir().unwrap();
        let profile = Profile::new(dir.path());
        let mut providers = Providers::new();
        let mut logins = Logins::open(&profile, &mut providers).unwrap();
        let command = dir.path().join("sail").to_string_lossy().into_owned();
        let source = AcpSource::Local { command: command.clone(), arguments: vec!["a b".into()] };
        let acp = Acp::of(source, &Registry::new(&profile), true).await.unwrap();
        let with = |id: &str| New { id: id.into(), acp: Some(acp.clone()), ..new(ACP, "") };
        for id in ["1st", "a b", ACP] {
            assert_eq!(logins.add(&mut providers, with(id)).unwrap_err().reason, Some(Reason::BadAccountId));
        }
        assert_eq!(logins.add(&mut providers, with("mine")).unwrap(), "mine");
        assert!(logins.add(&mut providers, with("mine")).is_err());

        let mut providers = Providers::new();
        let mut logins = Logins::open(&profile, &mut providers).unwrap();
        let account = providers["mine"].account();
        assert_eq!((account.name.as_str(), account.provider.as_str()), ("sail", ACP));
        assert!(account.own && account.missing);
        assert_eq!(logins.known[0].acp, Some(acp));
        logins.rename(&mut providers, "mine", "Boat").unwrap();
        assert_eq!(providers["mine"].account().name, "Boat");
        logins.remove(&mut providers, "mine").unwrap();
        assert!(providers.is_empty());
    }
}
