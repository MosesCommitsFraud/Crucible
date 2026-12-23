//! Kiro, whose newer engine speaks the protocol with many additions of its own under `_meta.kiro`.

use std::collections::HashSet;

use crucible_agent::SessionSpec;
use crucible_agent::process::who;
use crucible_proto::{Account, Mode, Model, Tool, ToolClass};
use serde_json::{Value, json};

use crate::agent::{Agent, Lacking, News, Steering, Whose, Wish};
use crate::provider::{Kind, Look};
use crate::tools::text;

const COMPACT: &str = "_kiro/session/compact";
/// What Kiro does for itself at the start of a session.
const OWN_CALL: &str = "fetch_cloud_config";
/// How the model ends an answer to a message that was added to the turn. It is meant for Kiro's own window.
const NOTE: &str = "[STEERING steer-";

pub static KIND: Kind = Kind {
    id: "kiro",
    name: "Kiro",
    program: "kiro-cli",
    // The other engine speaks something else, and with this login the tokens stay in Kiro.
    arguments: |_| &["acp", "--agent-engine=v3", "--auth-method=cli"],
    variables: &[],
    modes: &[Mode::Supervised, Mode::Full],
    sign_in: &["login"],
    sign_out: &["logout"],
    agent: |_| Box::new(Kiro::default()),
    look,
    history: None,
    more: None,
};

/// Asking must not start an update that is then cut off.
const STILL: (&str, &str) = ("KIRO_NO_AUTO_UPDATE", "1");

fn look(look: &Look, account: &mut Account) {
    let said = look.json(&["whoami", "--format", "json"], &[STILL]);
    let who_is = said.as_ref().filter(|it| it.get("account").is_none_or(|it| !it.is_null()));
    let Some(login) = who_is else {
        // Its models are not asked for, because that would open a browser to sign in.
        account.models.clear();
        (account.who, account.email) = (None, None);
        account.problem = Some("Kiro is not signed in".into());
        return;
    };
    account.who = who(login["email"].as_str(), None);
    account.email = login["email"].as_str().map(str::to_owned);
    let listed = look.json(&["chat", "--list-models", "--format", "json"], &[STILL]);
    account.models = models(&listed.unwrap_or_default());
}

/// The one that Kiro takes unless told otherwise comes first.
fn models(listed: &Value) -> Vec<Model> {
    let default = listed["default_model"].as_str().unwrap_or("auto");
    let models = listed["models"].as_array().into_iter().flatten().filter_map(|it| {
        let id = it["model_id"].as_str()?;
        let mut model = Model::new(id, it["model_name"].as_str().unwrap_or(id));
        model.efforts = efforts(id).iter().map(|it| (*it).to_owned()).collect();
        Some(model)
    });
    let mut models: Vec<Model> = models.collect();
    models.sort_by_key(|it| it.id != default);
    models
}

/// What Kiro 2.32 offered for its models. It only says so in a session.
fn efforts(model: &str) -> &'static [&'static str] {
    match model {
        "claude-opus-4.6" | "claude-sonnet-4.6" => &["low", "medium", "high", "max"],
        "kimi-k3" => &["low", "high", "max"],
        "claude-fable-5.1" | "claude-opus-5.5" | "claude-opus-5" | "claude-opus-4.8" | "claude-opus-4.7"
        | "claude-sonnet-5.5" | "claude-sonnet-5" => &["low", "medium", "high", "xhigh", "max"],
        "gpt-5.6-sol" | "gpt-5.6-terra" | "gpt-5.6-luna" => {
            &["none", "low", "medium", "high", "xhigh", "max"]
        }
        _ => &[],
    }
}

#[derive(Default)]
struct Kiro {
    /// Calls of its own that are still going on.
    own: HashSet<String>,
    note: Note,
}

/// Finds the note in text that arrives in pieces.
#[derive(Default)]
struct Note {
    /// A message was added, so there may be one.
    expected: bool,
    inside: bool,
    /// The end of the last piece, which may be how one begins.
    held: String,
}

impl Note {
    fn strip(&mut self, piece: &str) -> String {
        if !self.expected {
            return piece.to_owned();
        }
        let mut rest = std::mem::take(&mut self.held) + piece;
        let mut shown = String::new();
        loop {
            if self.inside {
                let Some(end) = rest.find(']') else { return shown };
                rest.drain(..=end);
                self.inside = false;
            }
            let Some(start) = rest.find(NOTE) else { break };
            shown.push_str(rest[..start].trim_end());
            rest.drain(..start + NOTE.len());
            self.inside = true;
        }
        let begun = (1..NOTE.len()).rev().find(|it| rest.ends_with(&NOTE[..*it])).unwrap_or(0);
        self.held = rest.split_off(rest.len() - begun);
        shown + &rest
    }
}

impl Agent for Kiro {
    fn name(&self) -> &'static str {
        KIND.name
    }

    /// It then runs the user's hooks itself.
    fn client(&self) -> Value {
        json!({ "kiro": { "hooks": { "enabled": true, "v2": true } } })
    }

    fn wishes(&self, spec: &SessionSpec) -> Vec<Wish> {
        // It works alone unless it is told not to. The mode it calls so chooses what its agent is good for.
        let alone = if spec.mode == Mode::Full { "on" } else { "off" };
        let model = spec.model.clone().map(|it| Wish::new("model", it).or(Lacking::Try));
        let mut wishes: Vec<Wish> = model.into_iter().collect();
        wishes.push(Wish::new("autopilot", alone).or(Lacking::Try));
        let effort = spec.effort.clone().map(|it| Wish { late: true, ..Wish::new("effortLevel", it) });
        wishes.extend(effort);
        wishes
    }

    fn lists_models(&self) -> bool {
        false
    }

    fn steering(&self, _: &Value) -> Option<Steering> {
        Some(Steering::Request("_session/steer"))
    }

    fn fork(&self, hello: &Value, at: &str) -> Option<Value> {
        let able = &hello["agentCapabilities"]["sessionCapabilities"]["fork"]["_meta"]["kiro"]["messageId"];
        (*able == true).then(|| json!({ "kiro": { "messageId": at } }))
    }

    fn compacts(&self, hello: &Value) -> Option<&'static str> {
        let methods = hello["agentCapabilities"]["_meta"]["kiro"]["extensionMethods"].as_array()?;
        methods.contains(&COMPACT.into()).then_some(COMPACT)
    }

    fn stops_late(&self) -> bool {
        true
    }

    fn see(&mut self, update: &mut Value) -> (Whose, Option<News>) {
        let kiro = update["_meta"]["kiro"].clone();
        let kind = text(&kiro["kind"]);
        let named = |key: &str| kiro[key].as_str().map(str::to_owned);
        match text(&update["sessionUpdate"]) {
            "session_info_update" => {
                let news = match kind {
                    "turn_start" => Some(News::Started),
                    "user_message_id_assigned" => named("userMessageId").map(News::Prompt),
                    "steering_injected" => {
                        self.note = Note { expected: true, ..Note::default() };
                        named("messageId").map(News::Read)
                    }
                    "steering_cleared" => {
                        self.note = Note::default();
                        None
                    }
                    _ => None,
                };
                return (Whose::Nobody, news);
            }
            "tool_call" | "tool_call_update" => {
                let call = text(&update["toolCallId"]).to_owned();
                if kiro["toolId"] == OWN_CALL {
                    self.own.insert(call.clone());
                }
                if self.own.contains(&call) {
                    if matches!(text(&update["status"]), "completed" | "failed") {
                        self.own.remove(&call);
                    }
                    return (Whose::Nobody, None);
                }
            }
            "agent_message_chunk" if kiro["agentSubtaskId"].is_null() => {
                update["content"]["text"] = self.note.strip(text(&update["content"]["text"])).into();
            }
            _ => {}
        }
        if let Some(message) = kiro["replayId"].as_str() {
            update["messageId"] = message.into();
        }
        let whose = match named("agentSubtaskId") {
            Some(child) if kind == "agent-subtask" => Whose::Starts(child),
            Some(child) => Whose::Child(child),
            None => Whose::Own,
        };
        (whose, None)
    }

    fn call(&self, tool: &mut Tool, update: &Value) {
        let kiro = &update["_meta"]["kiro"];
        if kiro["kind"] == "agent-subtask" {
            if let Some(name) = tool.input["name"].as_str() {
                tool.title = name.into();
            }
            if let Some(said) = update["rawOutput"].as_str() {
                tool.output = crucible_agent::clip(said);
            }
        }
        // A request may come without having told about the call.
        let consent = &kiro["consent"];
        if tool.class == ToolClass::Other {
            match text(&consent["capability"]) {
                "fs_write" => tool.class = ToolClass::Edit,
                "fs_read" => tool.class = ToolClass::Read,
                _ => {}
            }
        }
        if tool.title == tool.name
            && let Some(resource) = consent["resource"].as_str().filter(|it| !it.is_empty())
        {
            tool.title = resource.into();
        }
    }

    /// At the end of a turn it wants its changes accepted.
    fn request(&self, params: &Value) -> Option<(ToolClass, String)> {
        let kiro = &params["_meta"]["kiro"];
        if kiro["type"] != "turn_approval" {
            return None;
        }
        let files = kiro["files"].as_array().into_iter().flatten();
        let files = files.filter_map(|it| it["path"].as_str().or(it.as_str())).map(crate::rights::local);
        let mut names: Vec<&str> = Vec::new();
        for file in files {
            if !names.contains(&file) {
                names.push(file);
            }
        }
        Some((ToolClass::Edit, names.join(", ")))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use crucible_agent::{Ended, ProviderEvent};
    use crucible_proto::{ItemKind, Point, RequestKind, ToolState};

    use super::*;
    use crate::replay::{items, replay, spec, texts, tools};

    #[test]
    fn the_default_model_comes_first() {
        let listed = json!({ "default_model": "auto", "models": [
            { "model_id": "claude-opus-5.5", "model_name": "Claude Opus 5.5" }, { "model_id": "auto" }] });
        let models = models(&listed);
        assert_eq!(models.iter().map(|it| it.id.as_str()).collect::<Vec<_>>(), ["auto", "claude-opus-5.5"]);
        assert_eq!((models[0].efforts.len(), models[1].efforts.len()), (0, 5));
    }

    #[test]
    fn a_note_for_another_window_is_left_out() {
        let mut note = Note::default();
        assert_eq!(note.strip("[STEERING steer-1: a]"), "[STEERING steer-1: a]", "nobody added anything");
        note.expected = true;
        let said = ["Done [", "x] now.\n[STEER", "ING steer-1: the", " user]", " Bye ["];
        let shown: Vec<_> = said.iter().map(|it| note.strip(it)).collect();
        assert_eq!(shown, ["Done ", "[x] now.\n", "", "", " Bye "]);
    }

    fn played(spec: SessionSpec, recording: &str) -> Vec<ProviderEvent> {
        replay(Box::new(Kiro::default()), spec, recording)
    }

    fn with(model: &str, mode: Mode) -> SessionSpec {
        SessionSpec { model: Some(model.into()), ..spec(mode) }
    }

    const HAIKU: &str = "claude-haiku-4.5";

    #[test]
    fn a_change_is_asked_for_and_accepted_in_the_end() {
        let events =
            played(with(HAIKU, Mode::Supervised), include_str!("../fixtures/kiro-supervised.ndjson"));
        let asked = events.iter().filter_map(|it| match it {
            ProviderEvent::RequestOpened { kind: RequestKind::Permission { class, title, .. }, .. } => {
                Some((*class, title.as_str()))
            }
            _ => None,
        });
        let file = "kiro-permission-probe.txt";
        let whole = format!("/work/{file}");
        let asked: Vec<_> = asked.collect();
        assert_eq!(asked, [(ToolClass::Edit, file), (ToolClass::Edit, whole.as_str())]);
        let items = items(&events);
        let [write] = tools(&items)[..] else { panic!("{items:?}") };
        assert_eq!(
            (write.class, write.title.as_str(), write.state),
            (ToolClass::Edit, file, ToolState::Done)
        );
        assert!(write.diff.as_ref().unwrap().contains("+kiro permission probe"));
        assert_eq!(texts(&items), ["kiro permission done"]);
    }

    #[test]
    fn an_added_message_is_read_within_the_turn() {
        let events = played(with(HAIKU, Mode::Full), include_str!("../fixtures/kiro-steering.ndjson"));
        let items = items(&events);
        assert!(texts(&items).iter().all(|it| !it.contains("STEERING")), "{items:?}");
        assert!(texts(&items).last().unwrap().contains("steering fixture observed"));
        let ends = events.iter().filter(|it| matches!(it, ProviderEvent::TurnEnded { .. }));
        assert_eq!(ends.count(), 1);
    }

    #[test]
    fn the_effort_follows_the_model() {
        let spec = SessionSpec { effort: Some("high".into()), ..with("claude-opus-5.5", Mode::Full) };
        let events = played(spec, include_str!("../fixtures/kiro-effort.ndjson"));
        assert_eq!(texts(&items(&events)), ["kiro effort"]);
    }

    #[test]
    fn a_stop_reaches_the_subagent() {
        let events = played(with(HAIKU, Mode::Full), include_str!("../fixtures/kiro-subagent.ndjson"));
        let items = items(&events);
        let [task, command] = tools(&items)[..] else { panic!("{items:?}") };
        assert_eq!((task.class, command.class), (ToolClass::Task, ToolClass::Command));
        assert_eq!(command.parent.as_ref(), Some(&task.call));
        assert_eq!((task.state, command.state), (ToolState::Cancelled, ToolState::Cancelled));
        assert!(matches!(events.last(), Some(ProviderEvent::TurnEnded { how: Ended::Stopped, .. })));
    }

    #[test]
    fn it_compacts_when_asked() {
        let events = played(with(HAIKU, Mode::Full), include_str!("../fixtures/kiro-compaction.ndjson"));
        let ends = events.iter().filter(|it| matches!(it, ProviderEvent::TurnEnded { .. }));
        assert_eq!(ends.count(), 3);
        assert!(items(&events).iter().any(|it| matches!(it, ItemKind::Notice { .. })));
    }

    #[test]
    fn a_branch_begins_after_the_message_it_names() {
        let from = Point {
            native: "sess_00000000-0000-4000-8000-000000000001".into(),
            at: "00000000-0000-4000-9000-000000000001".into(),
        };
        let spec = SessionSpec { from: Some(from), ..with(HAIKU, Mode::Full) };
        let events = played(spec, include_str!("../fixtures/kiro-fork.ndjson"));
        let native = "sess_00000000-0000-4000-8000-000000000003".into();
        assert!(events.contains(&ProviderEvent::Session { native }));
        assert!(events.iter().any(|it| matches!(it, ProviderEvent::Reached { .. })));
    }

    #[test]
    fn what_it_does_for_itself_is_not_shown() {
        let events = played(with(HAIKU, Mode::Supervised), include_str!("../fixtures/kiro-own-call.ndjson"));
        assert!(tools(&items(&events)).is_empty());
    }
}
