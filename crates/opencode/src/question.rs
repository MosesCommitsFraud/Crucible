//! One question to OpenCode 2 in a session that is removed again. Asking a model directly is refused to accounts that
//! pay nothing.

use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use crucible_acp::tools::text;
use crucible_agent::question::{PATIENCE, Question, object};
use serde_json::{Value, json};
use tokio::sync::mpsc;

use crate::http::{Ask, Place};
use crate::server::{self, EVENTS};
use crate::{parts, talk};

/// What is left for removing the session.
const TIDYING: Duration = Duration::from_secs(10);

pub async fn answer(
    program: &Path,
    environment: Vec<(&'static str, String)>,
    question: &Question,
) -> Result<Value> {
    let said = server::with(program, environment, async |place| {
        let (said, mut news) = mpsc::channel(256);
        let events = place.clone();
        let listens = tokio::spawn(async move { events.events(EVENTS, said).await });
        let answer = in_session(&place, &mut news, question).await;
        listens.abort();
        answer
    });
    object(&said.await??)
}

async fn in_session(place: &Place, news: &mut mpsc::Receiver<Value>, question: &Question) -> Result<String> {
    let ask = async |method, path: String, body| {
        place.ask(&Ask { method, path, body, ..Ask::default() }).await.map_err(anyhow::Error::msg)
    };
    // Nothing said after its first word is missed.
    news.recv().await.context("OpenCode says nothing")?;
    let session = ask("POST", "/api/session".into(), Some(wanted(question)?)).await?;
    let session = session["data"]["id"].as_str().context("OpenCode began no session")?.to_owned();
    let path = format!("/api/session/{session}");
    let written = async {
        ask("POST", format!("{path}/prompt"), Some(prompt(question))).await?;
        let mut answer = Answer::default();
        loop {
            let event = news.recv().await.context("OpenCode stopped telling what it does")?;
            match answer.hear(&session, &event) {
                Heard::Nothing => {}
                Heard::Asks(request) => {
                    let no = "Tools are not available while writing a text.";
                    let body = json!({ "decision": "reject", "message": no });
                    let _ = ask("POST", format!("{path}/permission/{request}/reply"), Some(body)).await;
                }
                Heard::End(how) => return how.map_err(|it| anyhow!(it)),
            }
        }
    };
    let written = tokio::time::timeout(PATIENCE - TIDYING * 2, written).await;
    let _ = tokio::time::timeout(TIDYING, ask("DELETE", path, None)).await;
    written.unwrap_or_else(|_| bail!("OpenCode takes too long to answer"))
}

fn wanted(question: &Question) -> Result<Value> {
    let model = parts::model(&question.model, question.effort.as_deref());
    Ok(json!({
        "title": "Crucible",
        "location": { "directory": question.folder },
        "model": model.context("OpenCode does not know this model")?,
        // Some models refuse to answer where reading is denied outright. Each request is turned down instead.
        "permissions": [{ "action": "*", "resource": "*", "effect": "ask" }],
    }))
}

fn prompt(question: &Question) -> Value {
    let mut body = json!({ "text": question.prompt.text });
    if !question.prompt.images.is_empty() {
        body["files"] =
            question.prompt.images.iter().map(|it| json!({ "uri": talk::address(&it.path) })).collect();
    }
    body
}

#[derive(Debug, PartialEq)]
enum Heard {
    Nothing,
    /// It wants to use a tool. The value is the request.
    Asks(String),
    End(Result<String, String>),
}

/// The text of the answer, in parts.
#[derive(Default)]
struct Answer {
    parts: Vec<((String, u64), String)>,
}

impl Answer {
    fn hear(&mut self, session: &str, event: &Value) -> Heard {
        let data = &event["data"];
        if data["sessionID"] != session {
            return Heard::Nothing;
        }
        match text(&event["type"]) {
            "session.text.ended" => {
                let key = (text(&data["assistantMessageID"]).into(), data["ordinal"].as_u64().unwrap_or(0));
                self.parts.retain(|it| it.0 != key);
                self.parts.push((key, text(&data["text"]).into()));
                Heard::Nothing
            }
            "permission.asked" => Heard::Asks(text(&data["id"]).into()),
            "session.execution.succeeded" => {
                let parts: Vec<_> = self.parts.iter().map(|it| it.1.as_str()).collect();
                Heard::End(Ok(parts.join("\n")))
            }
            "session.execution.failed" => {
                let said = text(&data["error"]["message"]);
                Heard::End(Err(if said.is_empty() { "OpenCode gave no answer" } else { said }.into()))
            }
            "session.execution.interrupted" => Heard::End(Err("OpenCode was stopped".into())),
            _ => Heard::Nothing,
        }
    }
}

#[cfg(test)]
mod tests {
    use crucible_agent::question::Purpose;

    use super::*;

    #[test]
    fn a_session_has_to_ask_for_everything() {
        let question = Question {
            purpose: Purpose::Title,
            prompt: "Name this".into(),
            shape: json!({}),
            folder: "/none".into(),
            model: "some/model".into(),
            effort: Some("high".into()),
        };
        let wanted = wanted(&question).unwrap();
        assert_eq!(wanted["model"], json!({ "providerID": "some", "id": "model", "variant": "high" }));
        assert_eq!(wanted["permissions"], json!([{ "action": "*", "resource": "*", "effect": "ask" }]));
        assert_eq!(prompt(&question), json!({ "text": "Name this" }));
        assert!(super::wanted(&Question { model: "model".into(), ..question }).is_err());
    }

    #[test]
    fn an_answer_comes_in_parts() {
        let mut answer = Answer::default();
        let event = |kind: &str, data: Value| json!({ "type": kind, "data": data });
        let part = |ordinal: u64, text: &str| {
            let part =
                json!({ "sessionID": "s", "assistantMessageID": "m", "ordinal": ordinal, "text": text });
            event("session.text.ended", part)
        };
        for it in [part(0, "old"), part(0, "a"), part(1, "b")] {
            assert_eq!(answer.hear("s", &it), Heard::Nothing);
        }
        let asked = event("permission.asked", json!({ "sessionID": "s", "id": "per_1" }));
        assert_eq!(answer.hear("s", &asked), Heard::Asks("per_1".into()));
        assert_eq!(answer.hear("other", &asked), Heard::Nothing);
        let end = |kind: &str| event(kind, json!({ "sessionID": "s", "error": { "message": "no" } }));
        assert_eq!(answer.hear("s", &end("session.execution.succeeded")), Heard::End(Ok("a\nb".into())));
        assert_eq!(answer.hear("s", &end("session.execution.failed")), Heard::End(Err("no".into())));
    }
}
