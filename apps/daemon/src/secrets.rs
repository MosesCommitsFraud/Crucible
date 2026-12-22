//! Reads secrets that stay in a password manager. What was read is kept as long as the daemon runs, also that
//! something could not be, so that nobody is asked to unlock it again and again.

pub mod files;

use std::collections::{BTreeSet, HashMap};
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use crucible_agent::process;
use crucible_client::Profile;
use crucible_proto::{Failure, FailureKind, ItemId, Reason, SecretReference, SecretStore, SecretStoreChange};
use tokio::process::Command;

const FILE: &str = "secret-stores.json";
const PROGRAM: &str = "op";
/// Long enough to reach for a fingerprint reader.
const PATIENCE: Duration = Duration::from_secs(45);

/// Whether the program was content, and what it printed. `None` if it did not even start.
type Said = Pin<Box<dyn Future<Output = Option<(bool, String)>> + Send>>;
type Run = Box<dyn Fn(Vec<String>) -> Said + Send + Sync>;

#[derive(Clone)]
pub struct Secrets(Arc<Inner>);

struct Inner {
    path: PathBuf,
    stores: Mutex<Vec<SecretStore>>,
    /// By the account, so another one is asked anew.
    read: Mutex<HashMap<(String, String), Option<String>>>,
    /// One after the other, so that there is only one to unlock at a time.
    turn: tokio::sync::Mutex<()>,
    run: Run,
}

/// What is known of a secret without asking for it.
#[derive(Debug, PartialEq)]
pub enum Known {
    Unread,
    Refused,
    Is(String),
}

fn locked<T>(it: &Mutex<T>) -> MutexGuard<'_, T> {
    it.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Without its own daemon, which would wait for an answer that nobody can give it.
fn op(arguments: Vec<String>) -> Said {
    Box::pin(async move {
        let mut command = std::process::Command::new(process::find(PROGRAM)?);
        process::quiet(&mut command);
        let mut command = Command::from(command);
        command.arg("--cache=false").args(arguments).current_dir(std::env::temp_dir());
        command.stdin(std::process::Stdio::null()).kill_on_drop(true);
        let output = command.output().await.ok()?;
        // Never what it said, which could be a secret.
        log::info!("1Password ended with {}", output.status);
        Some((output.status.success(), String::from_utf8(output.stdout).ok()?))
    })
}

impl Secrets {
    pub fn open(profile: &Profile) -> Self {
        Self::with(profile.data().join(FILE), Box::new(op))
    }

    fn with(path: PathBuf, run: Run) -> Self {
        let kept = std::fs::read(&path).ok().and_then(|it| serde_json::from_slice(&it).ok());
        let stores = Mutex::new(kept.unwrap_or_default());
        Self(Arc::new(Inner {
            path,
            stores,
            read: Mutex::default(),
            turn: tokio::sync::Mutex::default(),
            run,
        }))
    }

    pub fn stores(&self) -> Vec<SecretStore> {
        locked(&self.0.stores).clone()
    }

    pub fn change(&self, change: SecretStoreChange) -> Result<(), Failure> {
        let mut stores = self.stores();
        match change {
            SecretStoreChange::Keep(new) => {
                let mut new = SecretStore {
                    name: new.name.trim().to_owned(),
                    account: new.account.trim().to_owned(),
                    ..new
                };
                let wrong = |why: &str| Failure::new(FailureKind::Invalid, why);
                if !new.has_name() || !new.has_account() {
                    return Err(wrong("a secret provider needs a name and an account"));
                }
                match stores.iter_mut().find(|it| it.id == new.id) {
                    Some(known) => *known = new,
                    None => {
                        let id = SecretStore::id_for(&new.name);
                        new.id = id.ok_or_else(|| wrong("the name needs a letter or digit"))?;
                        if stores.iter().any(|it| it.id == new.id) {
                            return Err(wrong("a secret provider with this name exists"));
                        }
                        stores.push(new);
                    }
                }
            }
            SecretStoreChange::Remove(id) => stores.retain(|it| it.id != id),
        }
        let internal = |error: String| Failure::new(FailureKind::Internal, error);
        let bytes = serde_json::to_vec_pretty(&stores).map_err(|error| internal(error.to_string()))?;
        crate::private::write(&self.0.path, &bytes).map_err(|error| internal(error.to_string()))?;
        *locked(&self.0.stores) = stores;
        Ok(())
    }

    /// What the user calls the place a secret lies in.
    pub fn called(&self, store: &str) -> String {
        let stores = locked(&self.0.stores);
        stores.iter().find(|it| it.id == store).map_or(store, |it| &it.name).to_owned()
    }

    fn place(&self, of: &SecretReference) -> Option<(String, String)> {
        let account = locked(&self.0.stores).iter().find(|it| it.id == of.store)?.account.clone();
        of.is_fine().then(|| (account, of.path.clone()))
    }

    pub fn known(&self, of: &SecretReference) -> Known {
        let Some(place) = self.place(of) else { return Known::Refused };
        match locked(&self.0.read).get(&place) {
            None => Known::Unread,
            Some(None) => Known::Refused,
            Some(Some(it)) => Known::Is(it.clone()),
        }
    }

    /// Asks for all that were not asked for yet.
    pub async fn read(&self, all: &[SecretReference]) {
        if all.iter().any(|it| self.known(it) == Known::Unread) {
            let _turn = self.0.turn.lock().await;
            let unread = all.iter().filter(|it| self.known(it) == Known::Unread);
            let places = unread.filter_map(|it| self.place(it)).collect();
            self.ask(places, false).await;
        }
    }

    /// Asks again. One that can be read no longer stays what it was for what runs with it.
    pub async fn check(&self, of: &SecretReference) -> Result<String, Failure> {
        let Some(place) = self.place(of) else { return Err(self.refused(of)) };
        let _turn = self.0.turn.lock().await;
        self.ask([place].into(), true).await.pop().flatten().ok_or_else(|| self.refused(of))
    }

    /// The secret itself, once it was asked for.
    pub async fn get(&self, of: &SecretReference) -> Result<String, Failure> {
        self.read(std::slice::from_ref(of)).await;
        match self.known(of) {
            Known::Is(secret) => Ok(secret),
            Known::Unread | Known::Refused => Err(self.refused(of)),
        }
    }

    fn refused(&self, of: &SecretReference) -> Failure {
        let why = format!(
            "could not read this secret from {}. Check its settings and that it is unlocked",
            self.called(&of.store)
        );
        Failure { reason: Some(Reason::NoSecret), ..Failure::new(FailureKind::Conflict, why) }
    }

    /// Returns what it was told now, in the order of the places.
    async fn ask(&self, places: BTreeSet<(String, String)>, again: bool) -> Vec<Option<String>> {
        let mut accounts: Vec<(String, Vec<String>)> = Vec::new();
        for (account, path) in places {
            match accounts.last_mut().filter(|it| it.0 == account) {
                Some(last) => last.1.push(path),
                None => accounts.push((account, vec![path])),
            }
        }
        let mut all = Vec::new();
        for (account, paths) in accounts {
            let mut said = vec![None; paths.len()];
            if tokio::time::timeout(PATIENCE, self.ask_account(&account, &paths, &mut said)).await.is_err() {
                log::warn!("1Password did not answer in time");
            }
            for (path, said) in paths.into_iter().zip(said) {
                let said = said.filter(|it| !it.trim().is_empty());
                let mut read = locked(&self.0.read);
                let place = (account.clone(), path);
                if said.is_some() || !again || !read.contains_key(&place) {
                    read.insert(place, said.clone());
                }
                all.push(said);
            }
        }
        all
    }

    async fn ask_account(&self, account: &str, paths: &[String], said: &mut [Option<String>]) {
        if paths.len() > 1
            && let Some(all) = self.together(account, paths).await
        {
            said.clone_from_slice(&all);
            return;
        }
        for (path, said) in paths.iter().zip(said) {
            let read = ["read", &format!("--account={account}"), "--no-newline", path].map(str::to_owned);
            *said = (self.0.run)(read.into()).await.filter(|it| it.0).map(|it| it.1);
        }
    }

    /// All in one go, so that it has to be unlocked only once. What stands between them is random, so no secret can
    /// pass for two.
    async fn together(&self, account: &str, paths: &[String]) -> Option<Vec<Option<String>>> {
        let between = format!("__{}__", ItemId::new());
        let names: String = paths.iter().map(|it| format!("{{{{ {it} }}}}{between}")).collect();
        let file = self.0.path.with_file_name(format!("secret-names-{}", ItemId::new()));
        let file = Gone(file);
        crate::private::write(&file.0, names.as_bytes()).ok()?;
        let named = file.0.to_string_lossy();
        let inject = ["inject", &format!("--account={account}"), "-i", &named].map(str::to_owned);
        let (_, said) = (self.0.run)(inject.into()).await.filter(|it| it.0)?;
        let mut parts: Vec<_> = said.split(&between).map(|it| Some(it.to_owned())).collect();
        let rest = parts.pop().flatten()?;
        (parts.len() == paths.len() && rest.trim().is_empty()).then_some(parts)
    }
}

/// A file that does not outlive its use.
struct Gone(PathBuf);

impl Drop for Gone {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[cfg(test)]
#[path = "secrets/tests.rs"]
pub mod tests;
