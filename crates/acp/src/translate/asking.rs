//! What an agent is asked apart from any thread: which sessions it keeps, what was said in one, to delete one, and to
//! forget its login.

use anyhow::{Result, anyhow, bail};
use crucible_agent::history;
use crucible_agent::past::{Past, name};
use crucible_agent::process;
use crucible_proto::{AgentSession, AgentSessions, Time};
use serde_json::{Value, json};
use tokio::process::Child;
use tokio::sync::mpsc;

use super::session::{INITIALIZE, LOCKED, LOGIN, SESSION};
use super::{greeting, line, tell};
use crate::agent::Agent;
use crate::tools::text;

/// So much of a name or a title is kept.
const TITLE: usize = 1024;
/// What a client answers that does not know a method.
const UNKNOWN: i64 = -32601;

/// Greets the agent, asks it one thing and gives its answer. `hear` gets what it tells about a session meanwhile. One
/// that wants a login first signs in as it does for a thread.
pub async fn ask(
    child: &mut Child,
    agent: &dyn Agent,
    name: &str,
    question: impl FnOnce(&Value) -> Result<(&'static str, Value)>,
    mut hear: impl FnMut(&Value),
) -> Result<Value> {
    let pipes = child.stdin.take().zip(child.stdout.take()).zip(child.stderr.take());
    let ((mut input, output), error) = pipes.ok_or_else(|| anyhow!("{name} has no input"))?;
    tokio::spawn(process::tail(error));
    let (lines, mut said) = mpsc::channel(16);
    let read = process::read_lines(output, lines, name);
    let gone = || anyhow!("{name} ended without an answer");
    let talk = async {
        tell(&mut input, &greeting(agent)).await.ok_or_else(gone)?;
        let (mut question, mut hello, mut asked) = (Some(question), Value::Null, String::new());
        let mut unlocking = false;
        loop {
            let message = said.recv().await.ok_or_else(gone)?;
            let message: Value = serde_json::from_str(&message).unwrap_or_default();
            if message["method"].is_string() {
                if message["method"] == "session/update" {
                    hear(&message["params"]["update"]);
                } else if !message["id"].is_null() {
                    // Nobody is there to answer it.
                    let error = json!({ "code": UNKNOWN, "message": "not available" });
                    let answer = line(&json!({ "id": message["id"], "error": error }));
                    tell(&mut input, &answer).await.ok_or_else(gone)?;
                }
                continue;
            }
            let failed = message["error"].is_object();
            let locked = failed && message["error"]["code"] == LOCKED && !unlocking;
            let next = match message["id"].as_u64() {
                Some(SESSION) if locked && agent.unlocks(&hello).is_some() => {
                    unlocking = true;
                    let method = agent.unlocks(&hello);
                    let params = json!({ "methodId": method });
                    line(&json!({ "id": LOGIN, "method": "authenticate", "params": params }))
                }
                Some(INITIALIZE | LOGIN | SESSION) if failed => {
                    let why = text(&message["error"]["message"]);
                    bail!("{}", if why.is_empty() { "it gave no reason" } else { why });
                }
                Some(INITIALIZE) => {
                    hello = message["result"].clone();
                    let Some(question) = question.take() else { continue };
                    let (method, params) = question(&hello["agentCapabilities"])?;
                    asked = line(&json!({ "id": SESSION, "method": method, "params": params }));
                    asked.clone()
                }
                Some(LOGIN) => asked.clone(),
                Some(SESSION) => return Ok(message["result"].clone()),
                _ => continue,
            };
            tell(&mut input, &next).await.ok_or_else(gone)?;
        }
    };
    tokio::select! {
        answer = talk => answer,
        () = async { read.await; std::future::pending().await } => Err(gone()),
    }
}

/// What it says it can do with its sessions: name them, delete them, and forget its login.
pub fn able(abilities: &Value) -> (bool, bool, bool) {
    let sessions = &abilities["sessionCapabilities"];
    let (lists, forgets) = (!sessions["list"].is_null(), !sessions["delete"].is_null());
    (lists, lists && forgets, !abilities["auth"]["logout"].is_null())
}

/// One part of its sessions, as it answers.
pub fn listed(answer: &Value) -> AgentSessions {
    let sessions = answer["sessions"].as_array().into_iter().flatten().filter_map(|it| {
        let title: String = text(&it["title"]).trim().chars().take(TITLE).collect();
        Some(AgentSession {
            session: it["sessionId"].as_str().filter(|it| !it.is_empty())?.to_owned(),
            title: Some(title).filter(|it| !it.is_empty()),
            changed: when(text(&it["updatedAt"])),
            here: false,
        })
    });
    AgentSessions { sessions: sessions.collect(), next: answer["nextCursor"].as_str().map(str::to_owned) }
}

fn when(text: &str) -> Option<Time> {
    history::time(text).or_else(|| history::time(&format!("{}Z", text.strip_suffix("+00:00")?)))
}

/// How a session is asked for so that its agent says again what was said in it. Nothing if it cannot do that.
pub fn repeats(abilities: &Value) -> bool {
    abilities["loadSession"] == true
}

/// Writes down what an agent repeats of a session. It says of no message when it was.
pub struct Listener {
    pub past: Past,
    at: Time,
    /// Who speaks, and the agent's name for the message.
    open: Option<(bool, String)>,
    words: String,
}

impl Listener {
    pub fn new(at: Time) -> Self {
        Self { past: Past::default(), at, open: None, words: String::new() }
    }

    pub fn hear(&mut self, update: &Value) {
        let user = match text(&update["sessionUpdate"]) {
            "user_message_chunk" => true,
            "agent_message_chunk" => false,
            "tool_call" | "agent_thought_chunk" => return self.close(),
            _ => return,
        };
        let whose = (user, text(&update["messageId"]).to_owned());
        if self.open.as_ref() != Some(&whose) {
            self.close();
            self.open = Some(whose);
        }
        if update["content"]["type"] == "text" {
            self.words.push_str(text(&update["content"]["text"]));
        }
    }

    fn close(&mut self) {
        let words = std::mem::take(&mut self.words);
        if let Some((user, _)) = self.open.take()
            && !words.trim().is_empty()
        {
            if user && self.past.title.is_none() {
                self.past.title = name(&words);
            }
            self.past.say(user, words.trim(), self.at);
        }
    }

    pub fn end(mut self) -> Past {
        self.close();
        self.past
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(kind: &str, words: &str) -> Value {
        json!({ "sessionUpdate": kind, "content": { "type": "text", "text": words } })
    }

    #[test]
    fn what_is_repeated_becomes_messages() {
        let mut listener = Listener::new(7);
        for (kind, words) in [
            ("user_message_chunk", "Fix "),
            ("user_message_chunk", "it"),
            ("agent_thought_chunk", "Hmm"),
            ("agent_message_chunk", "I look."),
            ("tool_call", ""),
            ("tool_call_update", ""),
            ("agent_message_chunk", "Done"),
            ("agent_message_chunk", "."),
            ("available_commands_update", ""),
            ("user_message_chunk", " "),
        ] {
            listener.hear(&said(kind, words));
        }
        let past = listener.end();
        let said: Vec<_> = past.said.iter().map(|it| (it.user, &*it.text, it.at)).collect();
        assert_eq!(said, [(true, "Fix it", 7), (false, "I look.", 7), (false, "Done.", 7)]);
        assert_eq!(past.title.as_deref(), Some("Fix it"));
    }

    #[test]
    fn sessions_without_a_name_or_a_known_time_are_listed_as_well() {
        let answer = json!({ "sessions": [
            { "sessionId": "a", "cwd": "/work", "title": " Boat ", "updatedAt": "1970-01-01T00:00:01Z" },
            { "sessionId": "b", "cwd": "/work", "title": null, "updatedAt": "1970-01-01T00:00:02+00:00" },
            { "sessionId": "c", "updatedAt": "yesterday" },
            { "title": "without an id" },
        ], "nextCursor": "" });
        let listed = listed(&answer);
        let sessions: Vec<_> =
            listed.sessions.iter().map(|it| (&*it.session, it.title.as_deref(), it.changed)).collect();
        assert_eq!(sessions, [("a", Some("Boat"), Some(1000)), ("b", None, Some(2000)), ("c", None, None)]);
        // Even an empty one means that there are more.
        assert_eq!(listed.next.as_deref(), Some(""));
    }

    #[test]
    fn it_can_only_do_what_it_says() {
        assert_eq!(able(&Value::Null), (false, false, false));
        let all = json!({ "sessionCapabilities": { "list": {}, "delete": {} }, "auth": { "logout": {} } });
        assert_eq!(able(&all), (true, true, true));
        assert!(!repeats(&all) && repeats(&json!({ "loadSession": true })));
    }
}
