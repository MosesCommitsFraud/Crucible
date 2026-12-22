//! Which model writes, if the user left that open or their choice cannot work now.

use crucible_proto::{Account, Chosen, ClassModel, Extras, KNOWN_GENERATORS, ModelClass, OTHER_GENERATOR};

/// The agents in the order they are asked.
const AGENTS: [&str; 3] = ["codex", "claude", "opencode"];
/// Costs nothing.
const FREE: &str = "opencode/big-pickle";
/// Enough for a few words.
const EFFORT: &str = "low";

fn ready(account: &Account) -> bool {
    let left = !account.limits.iter().any(|it| it.reached);
    account.capabilities.writes && !account.missing && !account.off() && account.problem.is_none() && left
}

fn is_generator(account: &Account) -> bool {
    let known = KNOWN_GENERATORS.iter().map(|it| it.0).chain(["ollama", OTHER_GENERATOR]);
    known.into_iter().any(|it| it == account.provider)
}

/// The one the user chose, or else the first cheap one. None rather than one that is not cheap: that is up to the
/// user.
pub fn pick(accounts: &[Account], classes: &[ClassModel], chosen: Option<&Chosen>) -> Option<Chosen> {
    if let Some(chosen) = chosen
        && let Some(account) = accounts.iter().find(|it| it.id == chosen.account && ready(it))
    {
        // It may take other efforts than the model before it.
        let model = account.models.iter().find(|it| it.id == chosen.model);
        let effort = chosen.effort.clone();
        let effort = effort.filter(|it| model.is_none_or(|model| model.efforts_in(account).contains(it)));
        return Some(Chosen { effort, ..chosen.clone() });
    }
    // A service that only writes costs money of its own, so the user has to choose it.
    let runs = |it: &&Account| ready(it) && !is_generator(it);
    let mut ready: Vec<&Account> = accounts.iter().filter(runs).collect();
    let rank = |it: &Account| AGENTS.iter().position(|agent| *agent == it.provider).unwrap_or(AGENTS.len());
    ready.sort_by_key(|it| (rank(it), it.own));
    ready.into_iter().find_map(|account| {
        let has = |id: &str| account.models.iter().find(|it| it.id == id);
        let mut cheap = classes.iter().filter(|it| it.class == ModelClass::Cheap && it.account == account.id);
        let model = has(FREE).or_else(|| cheap.find_map(|it| has(&it.model)))?;
        let effort = model.efforts_in(account).iter().find(|it| *it == EFFORT).cloned();
        Some(Chosen {
            account: account.id.clone(),
            model: model.id.clone(),
            effort,
            extras: Extras::default(),
        })
    })
}

#[cfg(test)]
mod tests {
    use crucible_proto::{Capabilities, Limit, Model};

    use super::*;
    use crate::classes::Classes;

    fn account(id: &str, provider: &str, models: &[&str]) -> Account {
        Account {
            id: id.into(),
            provider: provider.into(),
            own: id != provider,
            capabilities: Capabilities {
                writes: true,
                efforts: vec!["low".into(), "high".into()],
                ..Capabilities::default()
            },
            models: models.iter().map(|it| Model::new(*it, *it)).collect(),
            ..Account::default()
        }
    }

    fn picked(accounts: &[Account], chosen: Option<&Chosen>) -> Option<(String, String)> {
        let classes = Classes::default().of(accounts);
        pick(accounts, &classes, chosen).map(|it| (it.account, it.model))
    }

    fn pair(account: &str, model: &str) -> Option<(String, String)> {
        Some((account.into(), model.into()))
    }

    #[test]
    fn the_first_cheap_model_that_can_work_writes() {
        let mut accounts = [
            account("claude-1", "claude", &["claude-haiku-5-5"]),
            account("claude", "claude", &["claude-opus-5-6", "claude-haiku-5-5"]),
            account("opencode", "opencode", &["anthropic/claude-haiku-5-5", FREE]),
            account("codex", "codex", &["gpt-6.3-astra", "gpt-6-luna"]),
        ];
        assert_eq!(picked(&accounts, None), pair("codex", "gpt-6-luna"));
        let limit = |reached| Limit {
            window: "five_hour".into(),
            lasts: None,
            used: None,
            resets: None,
            warned: true,
            reached,
        };
        accounts[3].limits = vec![limit(false)];
        assert_eq!(picked(&accounts, None), pair("codex", "gpt-6-luna"));
        accounts[3].limits = vec![limit(true)];
        assert_eq!(picked(&accounts, None), pair("claude", "claude-haiku-5-5"), "its own login comes first");
        accounts[1].problem = Some("signed out".into());
        assert_eq!(picked(&accounts, None), pair("claude-1", "claude-haiku-5-5"));
        accounts[0].missing = true;
        assert_eq!(picked(&accounts, None), pair("opencode", FREE), "the free one comes first");
        accounts[2].capabilities.writes = false;
        assert_eq!(picked(&accounts, None), None);
        assert_eq!(picked(&[account("codex", "codex", &["gpt-6.3-astra"])], None), None, "it is not cheap");
    }

    #[test]
    fn the_choice_of_the_user_counts_while_it_can_work() {
        let mut accounts = [
            account("claude", "claude", &["claude-opus-5-6", "claude-haiku-5-5"]),
            account("codex", "codex", &["gpt-6-luna"]),
        ];
        accounts[0].models[1].steady = true;
        let chosen = |model: &str, effort: &str| Chosen {
            account: "claude".into(),
            model: model.into(),
            effort: Some(effort.into()),
            extras: Extras::default(),
        };
        let of = |accounts: &[Account], chosen: &Chosen| {
            pick(accounts, &Classes::default().of(accounts), Some(chosen))
        };
        let opus = chosen("claude-opus-5-6", "high");
        assert_eq!(of(&accounts, &opus), Some(opus.clone()));
        let steady = of(&accounts, &chosen("claude-haiku-5-5", "high")).unwrap();
        assert_eq!(steady.effort, None, "it thinks as it always does");
        accounts[0].missing = true;
        let other = of(&accounts, &opus).unwrap();
        assert_eq!((other.model.as_str(), other.effort.as_deref()), ("gpt-6-luna", Some("low")));
    }
}
