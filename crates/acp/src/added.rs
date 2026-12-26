//! An agent the user added. All that is known of it is how it starts; the rest it says when it is greeted.

use std::path::Path;

use crucible_agent::process;
use crucible_agent::{Environment, SessionSpec};
use crucible_proto::{Account, Mode, Model};
use serde_json::Value;

use crate::agent::{Agent, Lacking, Wish};
use crate::provider::Kind;
use crate::tools::text;

/// Stands for the model the agent takes by itself.
const USUAL: &str = "default";

#[derive(Clone, Debug, Default)]
pub struct Added {
    pub id: String,
    pub name: String,
    /// A path, or a name to look for.
    pub program: String,
    pub arguments: Vec<String>,
    pub variables: Vec<(String, String)>,
    pub version: Option<String>,
    /// How it signs in. Otherwise it is the first way it handles by itself.
    pub method: Option<String>,
}

impl Added {
    /// What the others are written down as. It stays as long as the daemon runs, for there are only ever a few.
    pub fn kind(self) -> &'static Kind {
        let kept = |it: String| -> &'static str { Box::leak(it.into_boxed_str()) };
        let variables = self.variables.into_iter().map(|(name, value)| (kept(name), kept(value)));
        Box::leak(Box::new(Kind {
            id: kept(self.id),
            name: kept(self.name),
            program: kept(self.program),
            arguments: |_| &[],
            variables: Box::leak(variables.collect::<Vec<_>>().into_boxed_slice()),
            modes: &[Mode::Supervised, Mode::AcceptEdits, Mode::Full],
            sign_in: &[],
            sign_out: &[],
            agent: |kind| Box::new(Plain(kind)),
            look: |_, _| {},
            history: None,
            more: Some(More { arguments: self.arguments, version: self.version, method: self.method }),
        }))
    }
}

/// What only one that was added has.
pub struct More {
    pub arguments: Vec<String>,
    pub version: Option<String>,
    method: Option<String>,
}

struct Plain(&'static Kind);

impl Agent for Plain {
    fn name(&self) -> &'static str {
        self.0.name
    }

    fn wishes(&self, spec: &SessionSpec) -> Vec<Wish> {
        let model = spec.model.clone().map(|it| {
            let lacking = if it == USUAL { Lacking::Skip } else { Lacking::Try };
            Wish::new("model", it).or(lacking)
        });
        let effort = spec.effort.clone().map(|it| Wish::new("thought_level", it));
        model.into_iter().chain(effort).collect()
    }

    fn thinking(&self) -> Option<&'static str> {
        Some("thought_level")
    }

    fn commands(&self) -> bool {
        true
    }

    fn unlocks(&self, hello: &Value) -> Option<String> {
        let chosen = self.0.more.as_ref().and_then(|it| it.method.clone());
        chosen.or_else(|| Some(text(&ways(hello, "agent").next()?["id"]).to_owned()))
    }
}

/// The ways to sign in that somebody has to see to. Without a word about it that is the agent.
fn ways<'a>(hello: &'a Value, who: &'a str) -> impl Iterator<Item = &'a Value> {
    let all = hello["authMethods"].as_array().into_iter().flatten();
    all.filter(move |it| it["type"].as_str().unwrap_or("agent") == who && it["id"].is_string())
}

/// What the program is started with to sign in, for one that does so in a terminal.
pub fn terminal(kind: &Kind, hello: &Value) -> Option<(Vec<String>, Environment)> {
    let more = kind.more.as_ref()?;
    let chosen = |it: &&Value| more.method.as_deref().is_none_or(|method| it["id"] == method);
    let way = ways(hello, "terminal").find(chosen)?;
    let words = way["args"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned);
    let variables = way["env"].as_object().into_iter().flatten();
    let variables = variables.filter_map(|(name, value)| Some((name.into(), value.as_str()?.into())));
    Some((more.arguments.iter().cloned().chain(words).collect(), variables.collect()))
}

/// Takes what it said about itself, and what the session it was asked for offers.
pub fn know(account: &mut Account, hello: &Value, session: Option<&[Model]>, agent: &dyn Agent) {
    let name = &account.name;
    if session.is_none() && agent.unlocks(hello).is_none() {
        let needs = ways(hello, "env_var").next().map(|it| {
            let names = it["vars"].as_array().into_iter().flatten().map(|it| text(&it["name"]));
            names.filter(|it| !it.is_empty()).collect::<Vec<_>>().join(", ")
        });
        let needs = needs.filter(|it| !it.is_empty()).map(|it| format!(": it needs the variable {it}"));
        account.problem = Some(format!("{name} is not signed in{}", needs.unwrap_or_default()));
    }
    account.models = session.unwrap_or_default().to_vec();
    if account.models.is_empty() {
        account.models.push(Model::new(USUAL, "Default"));
    }
}

/// Where the program is, for a name or a path.
pub fn located(program: &str) -> Option<std::path::PathBuf> {
    let path = Path::new(program);
    if path.is_absolute() { Some(path.to_owned()).filter(|it| it.is_file()) } else { process::find(program) }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn kind(method: Option<&str>) -> &'static Kind {
        let arguments = vec!["acp".into()];
        Added { name: "Mine".into(), arguments, method: method.map(str::to_owned), ..Added::default() }.kind()
    }

    #[test]
    fn it_signs_in_the_way_it_offers() {
        let hello = json!({ "authMethods": [
            { "id": "key", "type": "env_var", "vars": [{ "name": "MINE_KEY" }] },
            { "id": "shell", "type": "terminal", "args": ["login"], "env": { "A": "b", "C": 1 } },
            { "id": "browser" },
        ] });
        let agent = |kind: &'static Kind| (kind.agent)(kind);
        assert_eq!(agent(kind(None)).unlocks(&hello).as_deref(), Some("browser"));
        assert_eq!(agent(kind(Some("key"))).unlocks(&hello).as_deref(), Some("key"));
        let (words, variables) = terminal(kind(None), &hello).unwrap();
        assert_eq!(
            (words, variables),
            (vec!["acp".to_owned(), "login".into()], vec![("A".into(), "b".into())])
        );
        assert!(terminal(kind(Some("browser")), &hello).is_none());
    }

    #[test]
    fn what_it_lacks_to_begin_is_said() {
        let hello =
            json!({ "authMethods": [{ "id": "key", "type": "env_var", "vars": [{ "name": "MINE_KEY" }] }] });
        let agent = (kind(None).agent)(kind(None));
        let mut account = Account { name: "Mine".into(), ..Account::default() };
        know(&mut account, &hello, None, &*agent);
        assert_eq!(account.problem.as_deref(), Some("Mine is not signed in: it needs the variable MINE_KEY"));
        let mut account = Account { name: "Mine".into(), ..Account::default() };
        know(&mut account, &hello, Some(&[Model::new("a", "A")]), &*agent);
        assert_eq!((account.problem, account.models), (None, vec![Model::new("a", "A")]));
        // One without a list still has the model that it takes by itself.
        let mut account = Account::default();
        know(&mut account, &json!({}), Some(&[]), &*agent);
        assert_eq!((account.problem, account.models), (None, vec![Model::new(USUAL, "Default")]));
    }
}
