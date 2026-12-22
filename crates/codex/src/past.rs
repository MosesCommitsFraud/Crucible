//! What Codex's own records say was said. They hold every message twice: as the model got it, and as an event.

use crucible_agent::history::time;
use crucible_agent::past::{Past, Teller, name};
use crucible_proto::Time;
use serde::Deserialize;

#[derive(Deserialize)]
struct Line {
    timestamp: Option<String>,
    #[serde(rename = "type")]
    kind: String,
    payload: Payload,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Payload {
    #[serde(rename = "type")]
    kind: Option<String>,
    id: Option<String>,
    cwd: Option<String>,
    model: Option<String>,
    role: Option<String>,
    message: Option<String>,
    content: Option<Vec<Part>>,
    source: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct Part {
    #[serde(default)]
    text: String,
}

#[derive(Default)]
pub struct Codex {
    begun: bool,
}

/// Whether the program put it before the first message, so that the model knows where it is.
fn is_setting(text: &str) -> bool {
    const TAGS: [&str; 8] = [
        "<environment_context",
        "<user_instructions",
        "<INSTRUCTIONS",
        "<recommended_plugins",
        "<permissions",
        "<in-app-browser-context",
        "<external_codex_apps_open_page",
        "<turn_aborted",
    ];
    text.starts_with("# AGENTS.md instructions") || TAGS.iter().any(|it| text.starts_with(it))
}

fn ask(text: &str, at: Time, past: &mut Past) {
    let known = past.said.last().is_some_and(|it| it.user && it.text == text);
    if text.is_empty() || known || is_setting(text) {
        return;
    }
    if past.title.is_none() {
        past.title = name(text);
    }
    past.say(true, text, at);
}

impl Teller for Codex {
    fn read(&mut self, line: &str, past: &mut Past) {
        let Ok(Line { timestamp, kind, payload }) = serde_json::from_str(line) else { return };
        let at = timestamp.as_deref().and_then(time);
        match (kind.as_str(), payload.kind.as_deref(), at) {
            // Later ones are copied from the conversation this one branched off from.
            ("session_meta", ..) if !self.begun => {
                self.begun = true;
                past.inner = payload.source.is_some_and(|it| !it["subagent"].is_null());
                past.native = payload.id.filter(|it| !it.is_empty());
                past.folder = payload.cwd.map(Into::into);
            }
            ("turn_context", ..) => past.model = payload.model.or(past.model.take()),
            ("event_msg", Some("user_message"), Some(at)) => {
                ask(payload.message.unwrap_or_default().trim(), at, past);
            }
            ("response_item", Some("message"), Some(at)) => {
                let parts = payload.content.unwrap_or_default();
                let parts = parts.iter().map(|it| it.text.trim()).filter(|it| !it.is_empty());
                let text = parts.collect::<Vec<_>>().join("\n");
                match payload.role.as_deref() {
                    Some("user") => ask(&text, at, past),
                    Some("assistant") if !text.is_empty() => past.say(false, &text, at),
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn read(lines: &[(&str, Value)]) -> Past {
        let (mut codex, mut past) = (Codex::default(), Past::default());
        for (kind, payload) in lines {
            let line = json!({ "timestamp": "2026-12-20T10:00:00.000Z", "type": kind, "payload": payload });
            codex.read(&line.to_string(), &mut past);
        }
        past
    }

    fn message(role: &str, text: &str) -> (&'static str, Value) {
        let content = json!([{ "type": "input_text", "text": text }]);
        ("response_item", json!({ "type": "message", "role": role, "content": content }))
    }

    #[test]
    fn a_message_that_is_told_twice_counts_once() {
        let meta = |id: &str| ("session_meta", json!({ "id": id, "cwd": "/code/idea", "source": "cli" }));
        let past = read(&[
            meta("own"),
            meta("older"),
            message("developer", "Be brief"),
            message("user", "<environment_context>…</environment_context>"),
            message("user", "Fix it"),
            ("event_msg", json!({ "type": "user_message", "message": "Fix it" })),
            ("turn_context", json!({ "model": "gpt-6.2-sol" })),
            message("assistant", "Done."),
            ("event_msg", json!({ "type": "agent_message", "message": "Done." })),
            ("event_msg", json!({ "type": "user_message", "message": "Thanks" })),
        ]);
        let said: Vec<_> = past.said.iter().map(|it| (it.user, it.text.as_str())).collect();
        assert_eq!(said, [(true, "Fix it"), (false, "Done."), (true, "Thanks")]);
        assert_eq!((past.native.as_deref(), past.title.as_deref()), (Some("own"), Some("Fix it")));
        assert_eq!(
            (past.model.as_deref(), past.folder.clone()),
            (Some("gpt-6.2-sol"), Some("/code/idea".into()))
        );
        assert!(past.is_whole());
    }

    #[test]
    fn a_conversation_of_an_agent_with_its_own_is_not_the_users() {
        let source = json!({ "subagent": { "thread_spawn": { "parent_thread_id": "p" } } });
        assert!(read(&[("session_meta", json!({ "id": "a", "cwd": "/code", "source": source }))]).inner);
    }
}
