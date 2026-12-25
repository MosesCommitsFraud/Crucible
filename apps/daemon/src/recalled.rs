//! The models that each account had last. The programs take a while to say which there are, above all right after the
//! computer has started, and until then the user can choose from these.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use crucible_agent::process::changes;
use crucible_client::Profile;
use crucible_proto::{Account, Model};

use crate::Providers;
use crate::engine::Engine;

/// In the daemon's folder.
const FILE: &str = "models.json";
/// At the start many are looked at at once.
const GATHERING: Duration = Duration::from_millis(500);

type Kept = BTreeMap<String, Vec<Model>>;

pub struct Recalled {
    path: PathBuf,
    kept: Kept,
}

impl Recalled {
    /// Also tells the `providers`.
    pub fn open(profile: &Profile, providers: &Providers) -> Self {
        let path = profile.data().join(FILE);
        // Without it, they only have to be waited for.
        let kept: Kept =
            std::fs::read(&path).ok().and_then(|it| serde_json::from_slice(&it).ok()).unwrap_or_default();
        for (id, models) in &kept {
            if let Some(provider) = providers.get(id) {
                provider.recall(models.clone());
            }
        }
        Self { path, kept }
    }

    /// Writes down what they say from now on.
    pub async fn keep(mut self, engine: Engine) {
        let mut changes = changes();
        // Some may have been faster than this.
        changes.mark_changed();
        while changes.changed().await.is_ok() {
            tokio::time::sleep(GATHERING).await;
            changes.mark_unchanged();
            // The engine has stopped.
            let Ok(accounts) = engine.detected().await else { return };
            self.learn(&accounts);
        }
    }

    fn learn(&mut self, accounts: &[Account]) {
        let mut kept = self.kept.clone();
        kept.retain(|id, _| accounts.iter().any(|it| it.id == *id));
        // Whoever has no version was not looked at yet, or is not there.
        let known = accounts.iter().filter(|it| it.version.is_some() && it.problem.is_none());
        kept.extend(known.filter(|it| !it.models.is_empty()).map(|it| (it.id.clone(), it.models.clone())));
        if kept == self.kept {
            return;
        }
        let written = serde_json::to_vec(&kept).map_err(Into::into);
        if let Err(error) = written.and_then(|it| crate::private::write(&self.path, &it)) {
            log::warn!("the models of the agents were not kept: {error}");
        }
        self.kept = kept;
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::sync::Arc;

    use crucible_agent::process::SharedAccount;
    use crucible_agent::{Events, Provider, Session, SessionSpec};

    use super::*;

    struct Slow(SharedAccount);

    impl Provider for Slow {
        fn account(&self) -> Account {
            self.0.lock().clone()
        }

        fn recall(&self, models: Vec<Model>) {
            self.0.recall(models);
        }

        fn open(&self, _: &SessionSpec, _: Events) -> anyhow::Result<Box<dyn Session>> {
            anyhow::bail!("it only has models")
        }
    }

    #[test]
    fn the_models_of_last_time_are_offered_until_the_program_has_answered() {
        let folder = tempfile::tempdir().unwrap();
        let profile = Profile::new(folder.path());
        std::fs::create_dir_all(profile.data()).unwrap();
        let usual =
            Account { id: "a".into(), models: vec![Model::new("opus", "Opus")], ..Account::default() };
        let start = || {
            let slow = SharedAccount::new(usual.clone());
            let providers: Providers = [("a".to_owned(), Arc::new(Slow(slow.clone())) as _)].into();
            (Recalled::open(&profile, &providers), slow)
        };
        let (mut recalled, account) = start();
        recalled.learn(&[account.lock().clone()]);
        assert!(!recalled.path.exists(), "nothing was said yet");

        let models = vec![Model::new("claude-opus-5-6", "Opus 5.6")];
        (account.lock().version, account.lock().models) = (Some("1".into()), models.clone());
        recalled.learn(&[account.lock().clone()]);
        let (mut recalled, account) = start();
        assert_eq!(account.lock().models, models);

        // What the program has said counts more.
        account.lock().version = Some("2".into());
        account.recall(Vec::new());
        assert_eq!(account.lock().models, models);
        recalled.learn(&[]);
        assert_eq!(start().1.lock().models, usual.models);
    }
}
