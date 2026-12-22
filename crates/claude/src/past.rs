//! What Claude Code's own records say was said. It also writes down there what it shows itself: commands, their
//! output, and what it told the model on its own.

use crucible_agent::history::time;
use crucible_agent::past::{Past, Teller, name};
use serde::Deserialize;

use crate::history::NOBODY;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Line {
    #[serde(rename = "type", default)]
    kind: String,
    timestamp: Option<String>,
    session_id: Option<String>,
    cwd: Option<String>,
    ai_title: Option<String>,
    custom_title: Option<String>,
    #[serde(default)]
    is_sidechain: bool,
    #[serde(default)]
    is_meta: bool,
    #[serde(default)]
    is_compact_summary: bool,
    message: Option<Message>,
}

#[derive(Deserialize)]
struct Message {
    model: Option<String>,
    #[serde(default)]
    content: Option<Content>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Content {
    Text(String),
    Parts(Vec<Part>),
}

#[derive(Deserialize)]
struct Part {
    #[serde(rename = "type", default)]
    kind: String,
    #[serde(default)]
    text: String,
}

impl Content {
    fn text(self) -> String {
        let parts = match self {
            Self::Text(text) => return text.trim().to_owned(),
            Self::Parts(parts) => parts,
        };
        let parts = parts.iter().filter(|it| it.kind == "text").map(|it| it.text.trim());
        parts.filter(|it| !it.is_empty()).collect::<Vec<_>>().join("\n")
    }
}

/// What is between a pair of tags.
fn between<'a>(text: &'a str, tag: &str) -> Option<&'a str> {
    let rest = text.split_once(&format!("<{tag}>"))?.1;
    Some(rest.split_once(&format!("</{tag}>"))?.0.trim())
}

/// What the user typed, and whether it may name the conversation. `None` for what the program wrote.
fn typed(text: &str) -> Option<(String, bool)> {
    const PRINTED: [&str; 6] = [
        "<local-command-stdout>",
        "<local-command-stderr>",
        "<local-command-caveat>",
        "<bash-stdout>",
        "<bash-stderr>",
        "<task-notification>",
    ];
    if text.is_empty()
        || text.starts_with("[Request interrupted by user")
        || PRINTED.iter().any(|it| text.starts_with(it))
    {
        return None;
    }
    if text.starts_with("<bash-input>") {
        return Some((format!("!{}", between(text, "bash-input")?), false));
    }
    if text.starts_with("<command-name>") || text.starts_with("<command-message>") {
        let command = between(text, "command-name").filter(|it| !it.is_empty()).map(str::to_owned);
        let command = command.or_else(|| Some(format!("/{}", between(text, "command-message")?)))?;
        let with = between(text, "command-args").unwrap_or_default();
        return Some((format!("{command} {with}").trim_end().to_owned(), !with.is_empty()));
    }
    Some((text.to_owned(), true))
}

#[derive(Default)]
pub struct Claude {
    /// The name the user gave it. It counts more than the one a model gave it.
    given: Option<String>,
    made: Option<String>,
    /// From the first message that says what is wanted, or from a command alone.
    first: Option<String>,
    command: Option<String>,
}

impl Claude {
    fn title(&self) -> Option<String> {
        [&self.given, &self.made, &self.first, &self.command].into_iter().find_map(Clone::clone)
    }
}

impl Teller for Claude {
    fn read(&mut self, line: &str, past: &mut Past) {
        let Ok(it) = serde_json::from_str::<Line>(line) else { return };
        if it.is_sidechain {
            past.inner |= past.said.is_empty();
            return;
        }
        if it.is_meta || it.is_compact_summary {
            return;
        }
        past.native = it.session_id.filter(|it| !it.is_empty()).or(past.native.take());
        if past.folder.is_none() {
            past.folder = it.cwd.map(Into::into);
        }
        let named = |it: String| typed(it.trim()).filter(|(text, _)| text == it.trim()).map(|it| it.0);
        if let Some(title) = it.custom_title {
            // An empty one takes it back.
            self.given = named(title);
        }
        self.made = it.ai_title.and_then(named).or(self.made.take());
        let at = it.timestamp.as_deref().and_then(time);
        if let (Some(message), Some(at)) = (it.message, at) {
            let model = message.model.filter(|it| !it.is_empty() && it != NOBODY);
            let text = message.content.map(Content::text).unwrap_or_default();
            match it.kind.as_str() {
                "user" => {
                    if let Some((text, names)) = typed(&text) {
                        let into = if names { &mut self.first } else { &mut self.command };
                        if into.is_none() {
                            *into = name(&text);
                        }
                        past.say(true, &text, at);
                    }
                }
                "assistant" => {
                    // Errors of its own stand for an answer that no model gave.
                    if model.is_some() && !text.is_empty() {
                        past.say(false, &text, at);
                    }
                    past.model = model.or(past.model.take());
                }
                _ => {}
            }
        }
        past.title = self.title();
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn read(lines: &[Value]) -> Past {
        let (mut claude, mut past) = (Claude::default(), Past::default());
        lines.iter().for_each(|it| claude.read(&it.to_string(), &mut past));
        past
    }

    fn line(kind: &str, content: Value) -> Value {
        json!({
            "type": kind, "timestamp": "2026-12-20T10:00:00.000Z", "sessionId": "s", "cwd": "/code/idea",
            "message": { "role": kind, "model": (kind == "assistant").then_some("claude-opus-5-5"), "content": content },
        })
    }

    fn texts(past: &Past) -> Vec<(bool, &str)> {
        past.said.iter().map(|it| (it.user, it.text.as_str())).collect()
    }

    #[test]
    fn only_what_was_said_is_taken() {
        let past = read(&[
            line("user", json!("<local-command-caveat>Caveat</local-command-caveat>")),
            line("user", json!("<command-name>/clear</command-name>\n<command-args></command-args>")),
            line("user", json!([{ "type": "text", "text": "Fix the test\nIt fails." }, { "type": "image" }])),
            line(
                "assistant",
                json!([{ "type": "thinking", "thinking": "Hm" }, { "type": "text", "text": "Done." }]),
            ),
            line("assistant", json!([{ "type": "tool_use", "id": "t", "name": "Read", "input": {} }])),
            line("user", json!([{ "type": "tool_result", "tool_use_id": "t", "content": "long" }])),
            line("user", json!("<bash-input>ls</bash-input>")),
            line("user", json!("[Request interrupted by user]")),
        ]);
        let expected = [(true, "/clear"), (true, "Fix the test\nIt fails."), (false, "Done."), (true, "!ls")];
        assert_eq!(texts(&past), expected);
        assert_eq!(
            (past.title.as_deref(), past.model.as_deref()),
            (Some("Fix the test"), Some("claude-opus-5-5"))
        );
        assert_eq!((past.native.as_deref(), past.folder.clone()), (Some("s"), Some("/code/idea".into())));
        assert!(past.is_whole());
    }

    #[test]
    fn the_name_the_user_gave_counts_most() {
        let named = |key: &str, name: &str| json!({ "type": "x", "sessionId": "s", key: name });
        let lines = [line("user", json!("Hi")), named("customTitle", "Mine"), named("aiTitle", "Made")];
        assert_eq!(read(&lines).title.as_deref(), Some("Mine"));
        let taken_back = [&lines[..], &[named("customTitle", "")]].concat();
        assert_eq!(read(&taken_back).title.as_deref(), Some("Made"));
    }

    #[test]
    fn a_conversation_of_an_agent_with_its_own_is_not_the_users() {
        let mut first = line("user", json!("Look for it"));
        first["isSidechain"] = json!(true);
        assert!(read(&[first]).inner);
    }
}
