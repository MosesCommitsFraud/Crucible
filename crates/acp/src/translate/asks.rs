//! What the agent asks, and how the answers go back.

use crucible_agent::ProviderEvent;
use crucible_agent::process::Step;
use crucible_proto::{Answer, Choice, Question, RequestId, RequestKind};
use serde_json::{Value, json};

use super::{Translator, line};
use crate::agent::Reply;
use crate::form::{self, Field};
use crate::rights::{self, Touched};
use crate::tools::text;

pub struct Ask {
    /// The JSON its answer has to name.
    request: Value,
    wants: Wants,
}

enum Wants {
    /// The options that count for this one call.
    Permission {
        allow: Value,
        deny: Value,
    },
    /// What the options are called, and their ids.
    Option(Vec<(String, Value)>),
    Form(Vec<Field>),
    /// What it asked in a way of its own.
    Own(Value, Reply),
}

fn selected(option: &Value) -> Value {
    let outcome = if option.is_null() {
        json!({ "outcome": "cancelled" })
    } else {
        json!({ "outcome": "selected", "optionId": option })
    };
    json!({ "outcome": outcome })
}

impl Ask {
    fn say(&self, result: &Value) -> String {
        line(&json!({ "id": self.request, "result": result }))
    }

    pub fn answer(&self, answer: &Answer) -> String {
        self.say(&match (&self.wants, answer) {
            (Wants::Permission { allow, .. }, Answer::Allow) => selected(allow),
            // There is no place for a reason in the answer.
            (Wants::Permission { deny, .. }, _) => selected(deny),
            (Wants::Option(options), Answer::Choices { choices }) => {
                let label = choices.first().and_then(|it| it.first());
                let option = options.iter().find(|(name, _)| Some(name) == label);
                selected(option.map_or(&Value::Null, |(_, id)| id))
            }
            (Wants::Option(_), _) => selected(&Value::Null),
            (Wants::Form(fields), Answer::Choices { choices }) => match form::reply(fields, choices) {
                Some(content) => json!({ "action": "accept", "content": content }),
                None => json!({ "action": "cancel" }),
            },
            (Wants::Form(_), _) => json!({ "action": "decline" }),
            (Wants::Own(params, reply), answer) => reply(params, Some(answer)),
        })
    }

    /// The turn was stopped.
    pub fn cancel(&self) -> String {
        self.say(&match &self.wants {
            Wants::Form(_) => json!({ "action": "cancel" }),
            Wants::Own(params, reply) => reply(params, None),
            _ => selected(&Value::Null),
        })
    }
}

impl Translator {
    pub(super) fn ask(&mut self, request: &Value, params: &Value, step: &mut Step) {
        self.rouse();
        self.work(step);
        if self.agent.questions(params) {
            let title = text(&params["toolCall"]["title"]).to_owned();
            return self.choose(request, params, String::new(), title, step);
        }
        let of = |kind: &str| {
            let options = params["options"].as_array().into_iter().flatten();
            options.clone().find(|it| it["kind"] == kind).map_or(Value::Null, |it| it["optionId"].clone())
        };
        let (allow, deny) = (of("allow_once"), of("reject_once"));
        let call = &params["toolCall"];
        let (name, class, title, input, touched) = match self.agent.request(params) {
            Some((class, title)) => {
                let name = text(&call["title"]).to_owned();
                (name, class, title, Value::Null, Touched::default())
            }
            None => {
                let mut told = call.clone();
                if told["_meta"].is_null() {
                    told["_meta"] = params["_meta"].clone();
                }
                let whose = self.agent.asker(call);
                self.call(&told, &whose, step);
                let Some(call) = self.calls.get(text(&call["toolCallId"])) else {
                    return step.replies.push(line(&json!({ "id": request, "result": selected(&deny) })));
                };
                let tool = call.tool.clone();
                (tool.name, tool.class, tool.title, tool.input, call.touched.clone())
            }
        };
        let mode = self.agent.asks_in(self.spec.mode);
        if !allow.is_null() && rights::allowed(mode, class, &touched, &self.spec.workdir) {
            return step.replies.push(line(&json!({ "id": request, "result": selected(&allow) })));
        }
        if allow.is_null() && params["options"].as_array().is_some_and(|it| !it.is_empty()) {
            // What it offers instead goes further, which the user has to know.
            return self.choose(request, params, name, title, step);
        }
        let kind = RequestKind::Permission { tool: name, class, title, input, lasting: false };
        self.opens(request, kind, Wants::Permission { allow, deny }, step);
    }

    /// Lets the user pick one of the options themselves.
    fn choose(&mut self, request: &Value, params: &Value, header: String, text: String, step: &mut Step) {
        let options = params["options"].as_array().into_iter().flatten().map(|it| {
            let name = it["name"].as_str().or(it["optionId"].as_str()).unwrap_or_default();
            (name.to_owned(), it["optionId"].clone())
        });
        let options: Vec<_> = options.collect();
        let choice = |it: &(String, Value)| Choice { label: it.0.clone(), description: String::new() };
        let question =
            Question { header, text, multiple: false, options: options.iter().map(choice).collect() };
        let kind = RequestKind::Question { questions: vec![question] };
        self.opens(request, kind, Wants::Option(options), step);
    }

    pub(super) fn form(&mut self, request: &Value, params: &Value, step: &mut Step) {
        self.rouse();
        // One outside a turn would never be seen.
        let form = form::questions(params).filter(|_| params["mode"] != "url" && !self.idle());
        let Some((questions, fields)) = form else {
            return step.replies.push(line(&json!({ "id": request, "result": { "action": "decline" } })));
        };
        self.work(step);
        self.opens(request, RequestKind::Question { questions }, Wants::Form(fields), step);
    }

    pub(super) fn own_request(&mut self, method: &str, request: &Value, params: &Value, step: &mut Step) {
        self.rouse();
        let Some((kind, reply)) = self.agent.wants(method, params) else { return };
        if self.idle() {
            return step.replies.push(line(&json!({ "id": request, "result": reply(params, None) })));
        }
        self.work(step);
        self.opens(request, kind, Wants::Own(params.clone(), reply), step);
    }

    fn opens(&mut self, request: &Value, kind: RequestKind, wants: Wants, step: &mut Step) {
        let native = request.to_string();
        self.asks.insert(native.clone(), Ask { request: request.clone(), wants });
        step.events.push(ProviderEvent::RequestOpened { id: RequestId::new(), native, kind });
    }
}
