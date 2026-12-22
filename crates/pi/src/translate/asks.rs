//! What an extension asks. Crucible's own asks whether a tool may act.

use std::time::{Duration, Instant};

use crucible_acp::tools::text;
use crucible_agent::ProviderEvent;
use crucible_agent::process::Step;
use crucible_proto::{Answer, Choice, Mode, Question, RequestId, RequestKind, ToolClass};
use serde_json::{Value, json};

use super::Translator;
use crate::tools;

pub struct Ask {
    pub id: RequestId,
    /// The extension goes on without an answer then.
    pub until: Option<Instant>,
    native: String,
}

fn reply(native: &str, mut answer: Value) -> String {
    answer["type"] = "extension_ui_response".into();
    answer["id"] = native.into();
    format!("{answer}\n")
}

impl Ask {
    pub fn answer(&self, answer: &Answer) -> String {
        reply(
            &self.native,
            match answer {
                Answer::Allow | Answer::AllowSession | Answer::AllowAlways => json!({ "confirmed": true }),
                Answer::Deny { .. } | Answer::Saved { .. } => json!({ "confirmed": false }),
                Answer::Choices { choices } => match choices.first().and_then(|it| it.first()) {
                    Some(value) => json!({ "value": value }),
                    None => json!({ "cancelled": true }),
                },
            },
        )
    }

    pub fn cancel(&self) -> String {
        reply(&self.native, json!({ "cancelled": true }))
    }
}

impl Translator {
    pub(super) fn dialog(&mut self, event: &Value, step: &mut Step) {
        let method = text(&event["method"]);
        let (title, message) = (text(&event["title"]), text(&event["message"]));
        let kind = match method {
            "notify" => return self.notice(message.to_owned(), step),
            "confirm" => match self.permission(title, message) {
                Ok(kind) => kind,
                Err(yes) => return step.replies.push(reply(text(&event["id"]), json!({ "confirmed": yes }))),
            },
            "select" | "input" | "editor" => {
                let options = event["options"].as_array().into_iter().flatten().filter_map(Value::as_str);
                let options =
                    options.map(|it| Choice { label: it.to_owned(), description: String::new() }).collect();
                let more = if message.is_empty() { text(&event["placeholder"]) } else { message };
                let (header, text) = if more.trim().is_empty() { ("", title) } else { (title, more) };
                let (header, text) = (header.to_owned(), text.to_owned());
                RequestKind::Question { questions: vec![Question { header, text, multiple: false, options }] }
            }
            // How its own window looks.
            _ => return,
        };
        let native = text(&event["id"]).to_owned();
        if !self.running() || self.interrupted {
            // Nobody would see it.
            return step.replies.push(reply(&native, json!({ "cancelled": true })));
        }
        self.work(step);
        let patience = event["timeout"].as_u64().filter(|it| *it > 0).map(Duration::from_millis);
        let until = patience.map(|it| Instant::now() + it);
        let ask = Ask { id: RequestId::new(), until, native: native.clone() };
        step.events.push(ProviderEvent::RequestOpened { id: ask.id, native: native.clone(), kind });
        self.asks.insert(native, ask);
    }

    /// The answer, if it needs none of the user.
    fn permission(&self, title: &str, message: &str) -> Result<RequestKind, bool> {
        let about = serde_json::from_str::<Value>(message).unwrap_or_default()["crucible"].take();
        if !about.is_object() {
            let (tool, title) = (title.to_owned(), message.to_owned());
            return Ok(RequestKind::Permission {
                tool,
                class: ToolClass::Other,
                title,
                input: Value::Null,
                lasting: false,
                always: None,
            });
        }
        // What only reads was not asked about.
        if self.spec.mode == Mode::ReadOnly {
            return Err(false);
        }
        let (name, input) = (text(&about["tool"]), &about["input"]);
        // Another extension may have a tool of the same name.
        if about["builtin"] == true && tools::allowed(self.spec.mode, name, input, &self.spec.workdir) {
            return Err(true);
        }
        let known = self.calls.get(text(&about["call"])).map(|it| it.1.clone());
        let tool = known.unwrap_or_else(|| tools::new("", name, input, &self.spec.workdir));
        Ok(RequestKind::Permission {
            lasting: false,
            always: None,
            tool: tool.name,
            class: tool.class,
            title: tool.title,
            input: tool.input,
        })
    }
}
