//! How a session begins: new, continued or branched off, and with its settings.

use std::collections::HashMap;

use crucible_acp::tools::text;
use crucible_agent::process::Step;
use crucible_agent::{Prompt, ProviderEvent};
use crucible_proto::{COMPACT, Skill, SkillSource};
use serde_json::{Value, json};

use super::{Translator, Want};

impl Translator {
    pub(super) fn greet(&mut self) -> Vec<String> {
        vec![
            self.ask(Want::State, json!({ "type": "get_state" })),
            self.ask(Want::Models, json!({ "type": "get_available_models" })),
            self.ask(Want::Commands, json!({ "type": "get_commands" })),
            self.ask(Want::Leaf, json!({ "type": "get_entries" })),
        ]
    }

    /// Takes an answer that belongs to the beginning.
    pub(super) fn opened(&mut self, want: Want, data: &Value, error: Option<String>, step: &mut Step) {
        if let Some(error) = error {
            match want {
                Want::Commands | Want::Leaf => {}
                Want::Models => {
                    self.models = Some(Vec::new());
                    self.settle(step);
                }
                _ => {
                    step.lost =
                        matches!(want, Want::Places | Want::Branch) && crucible_agent::is_gone(&error);
                    step.fatal = Some(error);
                }
            }
            return;
        }
        match want {
            Want::Places => {
                let at = self.spec.from.as_ref().map(|it| it.at.clone()).unwrap_or_default();
                match next_message(data, &at) {
                    Ok(None) => step.replies.extend(self.greet()),
                    // It goes back to right before that message.
                    Ok(Some(entry)) => {
                        let line = self.ask(Want::Branch, json!({ "type": "fork", "entryId": entry }));
                        step.replies.push(line);
                    }
                    Err(()) => {
                        step.lost = true;
                        step.fatal = Some("Pi does not know this place of the session any more".into())
                    }
                }
            }
            Want::Branch if data["cancelled"] == true => {
                step.lost = true;
                step.fatal = Some("An extension of Pi refused to branch off".into());
            }
            Want::Branch => step.replies.extend(self.greet()),
            Want::State => {
                self.model = json!({ "provider": data["model"]["provider"], "modelId": data["model"]["id"] });
                self.window = data["model"]["contextWindow"].as_u64();
                self.effort = data["thinkingLevel"].as_str().map(str::to_owned);
                self.native = data["sessionFile"].as_str().map(str::to_owned);
                if self.native.is_none() {
                    step.fatal = Some("Pi does not keep this session".into());
                }
                self.settle(step);
            }
            Want::Models => {
                self.models = Some(data["models"].as_array().cloned().unwrap_or_default());
                step.models = Some(crate::models(&data["models"])).filter(|it| !it.is_empty());
                self.settle(step);
            }
            Want::Model => {
                self.window = data["contextWindow"].as_u64().or(self.window);
                // The model brings its own.
                self.effort = None;
                self.settle(step);
            }
            Want::Effort => self.settle(step),
            Want::Commands => step.events.push(ProviderEvent::Skills(skills(&data["commands"]))),
            Want::Leaf => self.leaf = data["leafId"].as_str().map(str::to_owned),
            _ => {}
        }
    }

    /// Makes the next setting, or goes to work once all of them are made.
    fn settle(&mut self, step: &mut Step) {
        let (Some(native), Some(models)) = (&self.native, &self.models) else { return };
        if self.ready || step.fatal.is_some() {
            return;
        }
        if let Some(wanted) = self.spec.model.take() {
            // Either part may have a slash itself, so the list knows better.
            let listed = models.iter().find(|it| crate::id(it).as_ref() == Some(&wanted));
            let model = match (listed, wanted.split_once('/')) {
                (Some(it), _) => json!({ "provider": it["provider"], "modelId": it["id"] }),
                (None, Some((provider, model))) => json!({ "provider": provider, "modelId": model }),
                (None, None) => {
                    step.fatal = Some(format!("Pi has no model {wanted}"));
                    return;
                }
            };
            if model != self.model {
                self.model.clone_from(&model);
                let mut request = model;
                request["type"] = "set_model".into();
                let line = self.ask(Want::Model, request);
                return step.replies.push(line);
            }
        }
        if let Some(effort) = self.spec.effort.take().filter(|it| self.effort.as_ref() != Some(it)) {
            let line = self.ask(Want::Effort, json!({ "type": "set_thinking_level", "level": effort }));
            return step.replies.push(line);
        }
        self.ready = true;
        step.events.push(ProviderEvent::Session { native: native.clone() });
        let early = std::mem::take(&mut self.early);
        if self.interrupted && self.open {
            self.finish(None, step);
        } else if !early.is_empty() {
            step.replies.extend(self.submit(Prompt::join(early), false));
        }
    }

    /// An extension may have gone on in another session.
    pub(super) fn moved(&mut self, state: &Value, step: &mut Step) {
        let Some(native) = state["sessionFile"].as_str().filter(|it| self.native.as_deref() != Some(*it))
        else {
            return;
        };
        self.native = Some(native.to_owned());
        self.leaf = None;
        step.events.push(ProviderEvent::Session { native: native.to_owned() });
    }
}

/// The user's first message after a place, which is where a branch has to end. Nothing if that is the end.
fn next_message(listed: &Value, at: &str) -> Result<Option<String>, ()> {
    let entries = || listed["entries"].as_array().into_iter().flatten();
    let parents: HashMap<&str, &str> = entries().map(|it| (text(&it["id"]), text(&it["parentId"]))).collect();
    if !parents.contains_key(at) {
        return Err(());
    }
    let asked: HashMap<&str, bool> =
        entries().map(|it| (text(&it["id"]), it["message"]["role"] == "user")).collect();
    // From an entry back to the place: whether it leads there, and the user's messages on the way.
    let way = |from: &str| {
        let (mut here, mut first, mut count) = (from.to_owned(), None, 0);
        while here != at {
            if asked.get(here.as_str()) == Some(&true) {
                first = Some(here.clone());
            }
            count += 1;
            here = parents.get(here.as_str()).filter(|_| count <= parents.len())?.to_string();
        }
        Some(first)
    };
    // What the session goes on from counts before what was left behind.
    if let Some(first) = way(text(&listed["leafId"])) {
        return Ok(first);
    }
    entries().find_map(|it| way(text(&it["id"])).flatten()).map(Some).ok_or(())
}

fn skills(commands: &Value) -> Vec<Skill> {
    let commands = commands.as_array().into_iter().flatten().filter_map(|it| {
        let (command, detail) = (it["name"].as_str()?, text(&it["description"]));
        Some(Skill {
            name: command.strip_prefix("skill:").unwrap_or(command).into(),
            detail: detail.into(),
            text: format!("/{command}"),
            switched_off: false,
            source: command.starts_with("skill:").then_some(SkillSource::Other),
        })
    });
    // The user finds that one under its own name.
    commands.filter(|it| it.text != COMPACT).collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_branch_ends_before_the_next_message() {
        let entry = |id: &str, parent: Value, role: &str| json!({ "id": id, "parentId": parent, "message": { "role": role } });
        let mut listed = json!({ "leafId": "f", "entries": [
            entry("a", Value::Null, "user"), entry("b", json!("a"), "assistant"),
            entry("c", json!("b"), "user"), entry("d", json!("c"), "assistant"),
            entry("e", json!("b"), "user"), entry("f", json!("e"), "assistant"),
        ] });
        assert_eq!(next_message(&listed, "b"), Ok(Some("e".into())), "the way it went counts");
        assert_eq!(next_message(&listed, "f"), Ok(None));
        assert_eq!(next_message(&listed, "d"), Err(()), "it cannot go there, as no message follows");
        assert_eq!(next_message(&listed, "gone"), Err(()));
        listed["leafId"] = "b".into();
        assert_eq!(next_message(&listed, "c"), Err(()));
        assert_eq!(next_message(&listed, "a"), Ok(None));
    }
}
