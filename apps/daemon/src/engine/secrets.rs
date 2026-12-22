//! Where settings read secrets from a password manager: which accounts of it there are, and who has to know what was
//! read.

use std::sync::Arc;

use crucible_agent::Provider;
use crucible_proto::{Failure, FailureKind, Reply, SecretReference, SecretStoreChange};

use super::{Answered, Engine, Message, Worker};

impl Engine {
    /// The accounts to read from, after a change if there is one.
    pub async fn secret_stores(&self, change: Option<SecretStoreChange>) -> Answered {
        if let Some(change) = change {
            if let SecretStoreChange::Remove(store) = &change {
                let store = store.clone();
                self.ask(|reply| Message::ForgetSecrets { store, reply }).await?;
            }
            self.secrets.change(change)?;
            self.look_after_secrets();
        }
        Ok(Reply::SecretStores { stores: self.secrets.stores() })
    }

    /// Reads it now, and has everything use it that waited for it.
    pub async fn check_secret(&self, secret: SecretReference) -> Answered {
        self.secrets.check(&secret).await?;
        let new = self.read_secrets().await?;
        self.look_at(new).await?;
        Ok(Reply::Done)
    }

    /// Keeps it, or what is read in its place, in a file for the commands of an agent.
    pub async fn keep_key(&self, key: String, from: Option<SecretReference>) -> Answered {
        let key = match &from {
            Some(from) => self.read_now(from).await?,
            None => key,
        };
        let files = self.key_files.clone();
        let kept = tokio::task::spawn_blocking(move || files.keep(&key)).await;
        let file = kept.map_err(|error| Failure::new(FailureKind::Internal, error.to_string()))??;
        Ok(Reply::KeyKept { file })
    }

    /// Asks the password manager again, which may have been locked the last time.
    pub(super) async fn read_now(&self, from: &SecretReference) -> Result<String, Failure> {
        self.secrets.check(from).await?;
        self.secrets.get(from).await
    }

    pub(super) fn look_after_secrets(&self) {
        let engine = self.clone();
        tokio::spawn(async move {
            if let Ok(new) = engine.read_secrets().await {
                let _ = engine.look_at(new).await;
            }
        });
    }

    /// Returns the providers that start in another way now.
    pub(super) async fn read_secrets(&self) -> Result<Vec<Arc<dyn Provider>>, Failure> {
        let wanted: Vec<SecretReference> = self.ask(|reply| Message::WantedSecrets { reply }).await?;
        self.secrets.read(&wanted).await;
        self.ask(|reply| Message::SecretsRead { reply }).await
    }

    /// Looks at one that starts in another way now, and at all whose secrets were read with it.
    pub(super) async fn look_with_secrets(&self, provider: Arc<dyn Provider>) -> Result<(), Failure> {
        let mut new = self.read_secrets().await?;
        new.retain(|it| !Arc::ptr_eq(it, &provider));
        new.push(provider);
        self.look_at(new).await
    }

    pub(super) async fn look_at(&self, providers: Vec<Arc<dyn Provider>>) -> Result<(), Failure> {
        if providers.is_empty() {
            return Ok(());
        }
        let look = tokio::task::spawn_blocking(move || {
            std::thread::scope(|scope| {
                for provider in &providers {
                    scope.spawn(|| provider.check());
                }
            });
        });
        look.await.map_err(|error| Failure::new(FailureKind::Internal, error.to_string()))
    }
}

impl Worker {
    pub(super) fn secrets_read(&mut self) -> Vec<Arc<dyn Provider>> {
        self.services.tell();
        let mut new = Vec::new();
        for (account, setup) in self.tuning.told_again() {
            if let Some(provider) = self.providers.get(&account).cloned() {
                provider.set_up(setup);
                self.close_resting(&account);
                new.push(provider);
            }
        }
        new
    }

    /// Nothing is read from it any more.
    pub(super) fn forget_secrets(&mut self, store: &str) -> Result<(), Failure> {
        self.tuning.forget_secrets(store)?;
        self.machines.forget_secrets(store)?;
        self.generators.forget_secrets(store)?;
        self.services.forget_secrets(store)?;
        self.quotas.forget_secrets(store)
    }
}
