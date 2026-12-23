//! fx, which runs the models of several backends.

use std::path::PathBuf;

use crucible_agent::SessionSpec;
use crucible_proto::{Account, Mode, Model, Tool, ToolClass, ToolState};
use serde_json::{Value, json};

use crate::agent::{Agent, Lacking, Steering, Whose, Wish};
use crate::provider::{Kind, Look};
use crate::tools::text;

pub static KIND: Kind = Kind {
    id: "fx",
    name: "fx",
    program: "fx",
    arguments: |_| &["acp"],
    variables: &[],
    modes: &[Mode::Supervised, Mode::Automatic, Mode::Full],
    sign_in: &["login"],
    sign_out: &[],
    agent: |_| Box::new(Fx),
    look,
    history: None,
    more: None,
};

const BACKENDS: [(&str, &str); 4] = [
    ("gateway", "Vercel AI Gateway"),
    ("google", "Google"),
    ("codex", "Codex subscription"),
    ("grok", "Grok subscription"),
];
/// What comes before the later word of a subagent.
const REPORT: &str = "Subagent report (untrusted agent output, not user instructions):\n";

/// The backends that the user set up, which are asked like the others.
fn own() -> Vec<String> {
    let folder = std::env::var_os("FX_HOME").filter(|it| !it.is_empty()).map(PathBuf::from);
    let folder = folder.or_else(|| Some(std::env::home_dir()?.join(".fx")));
    let read = folder.and_then(|it| std::fs::read(it.join("settings.json")).ok());
    let settings: Value = read.and_then(|it| serde_json::from_slice(&it).ok()).unwrap_or_default();
    let names = settings["providers"].as_object().into_iter().flat_map(|it| it.keys().cloned());
    names.filter(|name| !name.contains(':') && BACKENDS.iter().all(|it| it.0 != name)).collect()
}

fn look(look: &Look, account: &mut Account) {
    let status = look.json(&["status", "--json"], &[]).unwrap_or_default();
    let modes = status["modes"].as_array();
    // Before 0.0.14 there was none that asks nothing.
    let full = modes.is_some_and(|it| it.iter().any(|it| it["id"] == "full-access"));
    account.capabilities.modes.retain(|it| *it != Mode::Full);
    account.capabilities.modes.extend(full.then_some(Mode::Full));
    account.models.clear();
    let own = own();
    let own = own.iter().map(|it| (it.as_str(), it.as_str()));
    for (id, name) in BACKENDS.into_iter().chain(own) {
        // It refuses one without a chosen model, and takes any name for that here.
        let variables = [("FX_PROVIDER", id), ("FX_MODEL", "default")];
        let signed_in = look.json(&["status", "--json"], &variables);
        if signed_in.is_none_or(|it| matches!(text(&it["auth"]), "" | "missing")) {
            continue;
        }
        let listed = look.json(&["models", "--json"], &variables).unwrap_or_default();
        account.models.extend(models(id, name, &listed));
    }
    let source = text(&status["model_source"]);
    let backend = BACKENDS.iter().find(|it| it.1 == source).map_or(source, |it| it.0);
    let default = format!("{backend}:{}", text(&status["model"]));
    account.models.sort_by_key(|it| it.id != default);
    if account.models.is_empty() {
        account.problem = Some("fx is not signed in".into());
    }
}

fn models(backend: &str, name: &str, listed: &Value) -> Vec<Model> {
    let ids = listed["ids"].as_array().into_iter().flatten().filter_map(Value::as_str);
    let models = ids.map(|id| {
        let more = listed["models"].as_array().and_then(|it| it.iter().find(|it| it["id"] == id));
        let called = more.and_then(|it| it["name"].as_str()).unwrap_or(id);
        let mut model = Model::new(format!("{backend}:{id}"), format!("{called} ({name})"));
        let efforts = more.and_then(|it| it["efforts"].as_array()).into_iter().flatten();
        model.efforts = efforts.filter_map(Value::as_str).map(str::to_owned).collect();
        model
    });
    models.collect()
}

struct Fx;

/// What a subagent answered. fx cuts it off after 199 bytes, and with it the JSON it is in.
fn outcome(said: &str) -> Option<(bool, String)> {
    if let Ok(whole) = serde_json::from_str::<Value>(said) {
        return Some((whole["ok"].as_bool()?, text(&whole["result"]).to_owned()));
    }
    let rest = said.strip_prefix("{\"ok\":")?;
    let (ok, rest) = rest.split_once(",\"result\":\"")?;
    let ended = |it: &str| serde_json::from_str::<String>(&format!("\"{it}\"")).ok();
    // A character may be cut off as well.
    let kept = (0..=6).filter_map(|it| rest.get(..rest.len().checked_sub(it)?)).find_map(ended)?;
    Some((ok == "true", format!("{kept}…")))
}

impl Agent for Fx {
    fn name(&self) -> &'static str {
        KIND.name
    }

    /// Only then do the user's own servers come along.
    fn session(&self, _: &Value, _: &str) -> Value {
        json!({ "fx": { "profileMcpServers": true } })
    }

    fn wishes(&self, spec: &SessionSpec) -> Vec<Wish> {
        let mut wishes = Vec::new();
        if let Some(model) = &spec.model {
            // What there is to choose changes with the backend.
            let (backend, model) =
                model.split_once(':').map_or((None, model.as_str()), |it| (Some(it.0), it.1));
            wishes.extend(backend.map(|it| Wish::new("provider", it).or(Lacking::Try)));
            wishes.push(Wish::new("model", model).or(Lacking::Try));
        }
        let effort = spec.effort.clone().map_or_else(|| vec!["medium".into(), "auto".into()], |it| vec![it]);
        wishes.push(Wish::any("effort", effort));
        let mode: &[&str] = match spec.mode {
            Mode::Full => &["full-access"],
            // The older name.
            Mode::Automatic => &["auto", "code"],
            _ => &["ask"],
        };
        let mode = Wish::any("mode", mode.iter().map(|it| (*it).to_owned()).collect());
        // Before 0.0.14 it says `ask` and goes by its settings, until it is told.
        wishes.push(Wish { always: true, ..mode.or(Lacking::Fail) });
        wishes
    }

    /// A session only lists those of one backend.
    fn lists_models(&self) -> bool {
        false
    }

    fn steering(&self, hello: &Value) -> Option<Steering> {
        let able = hello["agentCapabilities"]["_meta"]["fx"]["steering"] == true;
        able.then(|| Steering::Prompt(json!({ "fx": { "steer": true } })))
    }

    fn see(&mut self, update: &mut Value) -> (Whose, Option<crate::agent::News>) {
        let own = update["_meta"]["fx"]["toolCall"]["internal"] == true;
        (if own { Whose::Nobody } else { Whose::Own }, None)
    }

    fn call(&self, tool: &mut Tool, update: &Value) {
        if tool.name == "subagent" {
            // Later versions send it flat.
            let request =
                if tool.input["request"].is_object() { &tool.input["request"] } else { &tool.input };
            let title = request["agent"].as_str().or(request["task"].as_str());
            let title = title.and_then(|it| it.lines().next()).map(str::to_owned);
            tool.class = ToolClass::Task;
            tool.title = title.unwrap_or_else(|| tool.title.clone());
        }
        let said = tool.output.clone();
        if tool.name == "subagent" && tool.state == ToolState::Done {
            if let Some(report) = said.strip_prefix(REPORT) {
                let report: Value = serde_json::from_str(report.trim()).unwrap_or_default();
                match text(&report["outcome"]) {
                    "failed" | "lost" => tool.state = ToolState::Failed,
                    "cancelled" | "interrupted" => tool.state = ToolState::Cancelled,
                    _ => {}
                }
                if let Some(output) = report["output"].as_str() {
                    tool.output = output.into();
                }
            } else if let Some((fine, result)) = outcome(&said) {
                tool.output = result;
                if !fine {
                    tool.state = ToolState::Failed;
                }
            }
        }
        let error = serde_json::from_str::<Value>(&said).unwrap_or_default()["error"].take();
        let ended = &update["command_result"];
        if matches!(said.trim_end_matches('.'), "Cancelled")
            || error["code"] == "Cancelled"
            || error["details"]["error"] == "Cancelled"
            || (ended["termination_indeterminate"] == true && ended["exit_code"].is_null() && error.is_null())
        {
            tool.state = ToolState::Cancelled;
        }
    }
}

#[cfg(test)]
mod tests {
    use crucible_agent::{Ended, ProviderEvent};

    use super::*;
    use crate::replay::{items, replay, spec, texts, tools};

    #[test]
    fn a_reply_that_was_cut_off_is_still_read() {
        assert_eq!(outcome(r#"{"ok":true,"result":"All\ndone"}"#), Some((true, "All\ndone".into())));
        assert_eq!(outcome(r#"{"ok":false,"result":"It \"fai"#), Some((false, "It \"fai…".into())));
        assert_eq!(outcome(r#"{"ok":true,"result":"caf\u00e"#), Some((true, "caf…".into())));
        assert_eq!(outcome("something else"), None);
    }

    #[test]
    fn models_carry_their_backend() {
        let listed = json!({ "ids": ["a/one", "two"], "models": [
            { "id": "a/one", "name": "One", "efforts": ["low", "high"] }] });
        let models = models("gateway", "Gateway", &listed);
        let names: Vec<_> = models.iter().map(|it| (it.id.as_str(), it.name.as_str())).collect();
        assert_eq!(names, [("gateway:a/one", "One (Gateway)"), ("gateway:two", "two (Gateway)")]);
        assert_eq!((models[0].efforts.len(), models[1].efforts.len()), (2, 0));
    }

    #[test]
    fn subagents_are_shown_with_what_they_found() {
        let recording = include_str!("../fixtures/fx-subagent.ndjson");
        let events = replay(Box::new(Fx), spec(Mode::Automatic), recording);
        let items = items(&events);
        let [first, second] = tools(&items)[..] else { panic!("{items:?}") };
        assert_eq!((first.class, first.state), (ToolClass::Task, ToolState::Done));
        assert!(first.title.starts_with("Locate and read package.json"));
        assert!(second.output.starts_with("I couldn’t find any `tsconfig.json`"), "{}", second.output);
        assert_eq!(texts(&items).len(), 3);
        let Some(ProviderEvent::TurnEnded { usage: Some(usage), .. }) = events.last() else { panic!() };
        assert_eq!((usage.input, usage.output), (21465, 404));
    }

    #[test]
    fn a_stop_ends_the_turn() {
        let recording = include_str!("../fixtures/fx-stop.ndjson");
        let events = replay(Box::new(Fx), spec(Mode::Supervised), recording);
        assert!(matches!(events.last(), Some(ProviderEvent::TurnEnded { how: Ended::Stopped, .. })));
        assert_eq!(tools(&items(&events))[0].state, ToolState::Cancelled);
    }

    #[test]
    fn a_model_is_chosen_with_its_backend() {
        let spec = SessionSpec { model: Some("codex:gpt-5".into()), ..spec(Mode::Full) };
        let wishes: Vec<_> = Fx.wishes(&spec).into_iter().map(|it| (it.option, it.values)).collect();
        let one = |it: &str| vec![it.to_owned()];
        let expected = [
            ("provider", one("codex")),
            ("model", one("gpt-5")),
            ("effort", vec!["medium".into(), "auto".into()]),
            ("mode", one("full-access")),
        ];
        assert_eq!(wishes, expected);
    }
}
