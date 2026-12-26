//! Model classes: which models count as strong, medium, cheap or local, in the order they are tried. Templates
//! and tasks name only a class, so a new model means changing one entry here.

use std::path::PathBuf;

use crucible_client::Profile;
use crucible_proto::{Account, ClassModel, Failure, FailureKind, ModelClass};

const FILE: &str = "model-classes.json";

#[derive(Default)]
pub struct Classes {
    path: Option<PathBuf>,
    /// What the user chose, `None` while they chose nothing and the suggestion holds.
    chosen: Option<Vec<ClassModel>>,
}

impl Classes {
    pub fn open(profile: &Profile) -> Self {
        let path = profile.data().join(FILE);
        let chosen = crate::private::load(&path);
        Self { path: Some(path), chosen }
    }

    /// The classes, as chosen or, until then, as suggested from the models the accounts have.
    pub fn of(&self, accounts: &[Account]) -> Vec<ClassModel> {
        self.chosen.clone().unwrap_or_else(|| suggest(accounts))
    }

    /// Puts the model into `class` at its end, or takes it out of any class with `None`.
    pub fn set(
        &mut self,
        accounts: &[Account],
        account: &str,
        model: &str,
        class: Option<ModelClass>,
    ) -> Result<(), Failure> {
        let mut all = self.of(accounts);
        all.retain(|it| !(it.account == account && it.model == model));
        if let Some(class) = class {
            all.push(ClassModel { account: account.to_owned(), model: model.to_owned(), class });
        }
        self.chosen = Some(all);
        let Some(path) = &self.path else { return Ok(()) };
        let internal = |error: String| Failure::new(FailureKind::Internal, error);
        let written = serde_json::to_vec_pretty(&self.chosen).map_err(|error| internal(error.to_string()))?;
        crate::private::write(path, &written).map_err(|error| internal(error.to_string()))
    }

    /// The first model of `class` whose account can be used now and `fits`, with that account.
    pub fn pick(
        &self,
        accounts: &[Account],
        class: ModelClass,
        fits: impl Fn(&Account) -> bool,
    ) -> Option<(String, String)> {
        let usable = |id: &str| {
            let works = |it: &Account| !it.missing && !it.off() && it.problem.is_none();
            accounts.iter().any(|it| it.id == id && works(it) && fits(it))
        };
        self.of(accounts)
            .into_iter()
            .filter(|it| it.class == class && usable(&it.account))
            .map(|it| (it.account, it.model))
            .next()
    }
}

/// What a model is likely to be, by its name.
fn class_of(model: &str) -> Option<ModelClass> {
    let model = model.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|it| model.contains(it));
    if has(&["crucible-ollama/", "crucible-llama/", "ollama/"]) {
        Some(ModelClass::Local)
    } else if has(&["opus", "fable"]) {
        Some(ModelClass::Strong)
    } else if has(&["sonnet"]) {
        Some(ModelClass::Medium)
    } else if has(&["haiku", "luna", "flash"])
        || model.split(|it: char| !it.is_ascii_alphanumeric()).any(|it| it == "mini")
    {
        // Gemini and MiniMax are no small models by their name.
        Some(ModelClass::Cheap)
    } else {
        None
    }
}

fn suggest(accounts: &[Account]) -> Vec<ClassModel> {
    let all = accounts.iter().flat_map(|account| account.models.iter().map(move |model| (account, model)));
    all.filter_map(|(account, model)| {
        let class = class_of(&model.id)?;
        Some(ClassModel { account: account.id.clone(), model: model.id.clone(), class })
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crucible_proto::Model;

    fn account(id: &str, models: &[&str]) -> Account {
        Account {
            id: id.into(),
            name: id.into(),
            provider: id.into(),
            signs_in: true,
            models: models.iter().map(|it| Model::new(*it, *it)).collect(),
            ..Account::default()
        }
    }

    #[test]
    fn models_are_sorted_into_classes_until_the_user_chooses() {
        let accounts = [
            account("claude", &["claude-opus-5-5", "claude-sonnet-5-5", "claude-haiku-5-5", "default"]),
            account("opencode", &["crucible-ollama/qwen2.5-coder:7b"]),
        ];
        let dir = tempfile::tempdir().unwrap();
        let mut classes = Classes::open(&Profile::new(dir.path()));
        let classes_of = |classes: &Classes| {
            classes.of(&accounts).into_iter().map(|it| (it.model, it.class)).collect::<Vec<_>>()
        };
        assert_eq!(
            classes_of(&classes),
            [
                ("claude-opus-5-5".to_owned(), ModelClass::Strong),
                ("claude-sonnet-5-5".to_owned(), ModelClass::Medium),
                ("claude-haiku-5-5".to_owned(), ModelClass::Cheap),
                ("crucible-ollama/qwen2.5-coder:7b".to_owned(), ModelClass::Local),
            ]
        );
        assert_eq!(
            classes.pick(&accounts, ModelClass::Cheap, |_| true),
            Some(("claude".into(), "claude-haiku-5-5".into()))
        );

        // A model moved to another class goes to its end, and that stays after a restart.
        classes.set(&accounts, "claude", "claude-sonnet-5-5", Some(ModelClass::Cheap)).unwrap();
        classes.set(&accounts, "claude", "claude-haiku-5-5", None).unwrap();
        let again = Classes::open(&Profile::new(dir.path()));
        assert_eq!(
            again.pick(&accounts, ModelClass::Cheap, |_| true),
            Some(("claude".into(), "claude-sonnet-5-5".into()))
        );
        assert_eq!(again.pick(&accounts, ModelClass::Medium, |_| true), None);
        assert!(classes_of(&again).iter().all(|(model, _)| model != "claude-haiku-5-5"));
    }

    #[test]
    fn an_account_that_cannot_work_is_passed_over() {
        let mut broken = account("claude", &["claude-opus-5-5"]);
        broken.problem = Some("signed out".into());
        let accounts = [broken, account("codex", &["gpt-6.3-astra"])];
        let mut classes = Classes::default();
        classes.set(&accounts, "codex", "gpt-6.3-astra", Some(ModelClass::Strong)).unwrap();
        assert_eq!(
            classes.pick(&accounts, ModelClass::Strong, |_| true),
            Some(("codex".into(), "gpt-6.3-astra".into()))
        );
    }

    #[test]
    fn a_family_is_not_small_by_its_name() {
        for small in ["gpt-5.6-mini", "o4-mini-high", "gemini-3-flash"] {
            assert_eq!(class_of(small), Some(ModelClass::Cheap), "{small}");
        }
        for other in ["google/gemini-3-pro", "minimax-m2", "MiniMax-M2.5"] {
            assert_eq!(class_of(other), None, "{other}");
        }
    }
}
