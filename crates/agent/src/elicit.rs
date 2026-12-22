//! What an MCP server asks the user through its agent: whether it may do something, or a form to fill in.

use crucible_proto::{Answer, RequestKind, ToolClass};
use serde_json::{Value, json};

use crate::form::{self, Field};

/// A request that waits for its answer.
#[derive(Debug, PartialEq)]
pub struct Elicited {
    /// Empty if only a yes or no is wanted.
    fields: Vec<Field>,
    /// How long a yes may last, as the server offers it.
    lasts: Vec<String>,
}

/// `params` are the server's own, as MCP writes them. Nothing comes back if no request can stand for it, such as for
/// a page that has to be opened.
pub fn request(server: &str, params: &Value) -> Option<(RequestKind, Elicited)> {
    if params["mode"].as_str().is_some_and(|it| !it.to_lowercase().ends_with("form")) {
        return None;
    }
    let meta = &params["_meta"];
    let lasts: Vec<String> = match &meta["persist"] {
        Value::String(one) => vec![one.clone()],
        more => more.as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect(),
    };
    let message = params["message"].as_str().unwrap_or_default().trim();
    let empty = params["requestedSchema"]["properties"].as_object().is_none_or(|it| it.is_empty());
    if empty {
        let kind = RequestKind::Permission {
            tool: server.to_owned(),
            class: ToolClass::Other,
            title: message.to_owned(),
            input: meta["tool_params"].clone(),
            lasting: lasts.iter().any(|it| it == SESSION),
            always: None,
        };
        return Some((kind, Elicited { fields: Vec::new(), lasts }));
    }
    let (mut questions, fields) = form::questions(params)?;
    // A field with words of its own would hide what this is about.
    if let Some(first) = questions.first_mut().filter(|it| !message.is_empty() && it.text != message) {
        first.text = format!("{message}\n\n{}", first.text);
    }
    Some((RequestKind::Question { questions }, Elicited { fields, lasts }))
}

const SESSION: &str = "session";

/// Says that nobody saw the request, which is not the same as a no.
pub fn unseen() -> Value {
    json!({ "action": "cancel" })
}

impl Elicited {
    /// Whether it only asks for leave, which an agent with all rights has.
    pub fn is_permission(&self) -> bool {
        self.fields.is_empty()
    }

    pub fn reply(&self, answer: &Answer) -> Value {
        match answer {
            Answer::Allow if self.is_permission() => json!({ "action": "accept", "content": {} }),
            Answer::AllowSession if self.is_permission() => {
                json!({ "action": "accept", "content": {}, "_meta": { "persist": SESSION } })
            }
            Answer::Choices { choices } if !self.is_permission() => {
                let Some(content) = form::reply(&self.fields, choices) else { return unseen() };
                let chosen = content.as_object().into_iter().flatten().filter_map(|it| it.1.as_str());
                let chosen: Vec<&str> = chosen.collect();
                let lasts = self.lasts.iter().find(|it| chosen.contains(&it.as_str())).cloned();
                let mut reply = json!({ "action": "accept", "content": content });
                if let Some(lasts) = lasts {
                    reply["_meta"] = json!({ "persist": lasts });
                }
                reply
            }
            _ => json!({ "action": "decline" }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_form_without_fields_asks_for_leave() {
        let empty = json!({ "type": "object", "properties": {} });
        let params = json!({ "mode": "form", "message": "Allow docs to run search?", "requestedSchema": empty,
            "_meta": { "persist": ["session", "always"], "tool_params": { "query": "x" } } });
        let (kind, asked) = request("docs", &params).unwrap();
        let RequestKind::Permission { tool, title, input, lasting, .. } = kind else { panic!("{kind:?}") };
        assert_eq!((tool.as_str(), title.as_str()), ("docs", "Allow docs to run search?"));
        assert!(lasting && input["query"] == "x");
        assert_eq!(asked.reply(&Answer::Allow), json!({ "action": "accept", "content": {} }));
        assert_eq!(asked.reply(&Answer::AllowSession)["_meta"]["persist"], "session");
        assert_eq!(asked.reply(&Answer::Deny { reason: String::new() }), json!({ "action": "decline" }));
        let plain = json!({ "message": "Sure?" });
        let (kind, _) = request("docs", &plain).unwrap();
        assert!(matches!(kind, RequestKind::Permission { lasting: false, .. }));
    }

    #[test]
    fn a_form_with_fields_is_a_question() {
        let approval = json!({ "type": "string", "title": "Access", "description": "How long?", "oneOf": [
            { "const": "once", "title": "Allow once" }, { "const": "session", "title": "For this session" }] });
        let schema =
            json!({ "type": "object", "properties": { "approval": approval }, "required": ["approval"] });
        let params =
            json!({ "message": "Use Safari?", "requestedSchema": schema, "_meta": { "persist": "session" } });
        let (kind, asked) = request("computer", &params).unwrap();
        let RequestKind::Question { questions } = kind else { panic!("{kind:?}") };
        assert_eq!(questions[0].text, "Use Safari?\n\nHow long?");
        let choose = |it: &str| Answer::Choices { choices: vec![vec![it.to_owned()]] };
        assert_eq!(
            asked.reply(&choose("For this session")),
            json!({ "action": "accept", "content": { "approval": "session" }, "_meta": { "persist": "session" } })
        );
        assert!(asked.reply(&choose("Allow once")).get("_meta").is_none());
        assert_eq!(asked.reply(&choose("else")), unseen());
        // A yes without the answers would be a lie.
        assert_eq!(asked.reply(&Answer::Allow), json!({ "action": "decline" }));
    }

    #[test]
    fn a_page_to_open_cannot_be_asked() {
        assert!(
            request("docs", &json!({ "mode": "url", "message": "Sign in", "url": "https://x" })).is_none()
        );
        let odd = json!({ "type": "object", "properties": { "it": { "type": "object" } } });
        assert!(request("docs", &json!({ "message": "?", "requestedSchema": odd })).is_none());
    }
}
