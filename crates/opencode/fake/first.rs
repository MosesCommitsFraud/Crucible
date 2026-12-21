//! Behaves like `opencode acp` of version 1, as far as the tests need it. Its message says what to do.

#![allow(clippy::unwrap_used)]

use std::io::{BufRead, Write};

use serde_json::{Value, json};

fn say(mut line: Value) {
    line["jsonrpc"] = "2.0".into();
    let mut out = std::io::stdout().lock();
    writeln!(out, "{line}").unwrap();
    out.flush().unwrap();
}

fn text(words: &str) {
    let content = json!({ "type": "text", "text": words });
    let update = json!({ "sessionUpdate": "agent_message_chunk", "content": content });
    say(json!({ "method": "session/update", "params": { "sessionId": "s", "update": update } }));
}

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("--version") => return println!("1.8.7"),
        Some("models") => return println!("some/model"),
        _ => {}
    }
    let mut prompt = Value::Null;
    for line in std::io::stdin().lock().lines() {
        let line: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let (id, params) = (&line["id"], &line["params"]);
        let answer = |result: Value| say(json!({ "id": id, "result": result }));
        let end =
            |prompt: &Value, reason: &str| say(json!({ "id": prompt, "result": { "stopReason": reason } }));
        match line["method"].as_str() {
            Some("initialize") => {
                answer(json!({ "agentCapabilities": { "sessionCapabilities": { "resume": {} } } }));
            }
            Some("session/new") => answer(json!({ "sessionId": "s" })),
            Some("session/resume") => say(json!({ "id": id, "error": { "message": "no such thread" } })),
            Some("session/cancel") => end(&prompt, "cancelled"),
            Some("session/prompt") => {
                prompt = id.clone();
                match params["prompt"][0]["text"].as_str().unwrap() {
                    "ask" => {
                        let call = json!({ "toolCallId": "c", "title": "bash", "kind": "execute" });
                        let options = json!([
                            { "optionId": "yes", "kind": "allow_once" },
                            { "optionId": "no", "kind": "reject_once" },
                        ]);
                        let params = json!({ "sessionId": "s", "toolCall": call, "options": options });
                        say(json!({ "id": 0, "method": "session/request_permission", "params": params }));
                    }
                    "hang" => {}
                    "crash" => {
                        eprintln!("out of memory");
                        std::process::exit(3);
                    }
                    words => {
                        text(words);
                        end(&prompt, "end_turn");
                    }
                }
            }
            None => {
                text(line["result"]["outcome"]["optionId"].as_str().unwrap());
                end(&prompt, "end_turn");
            }
            Some(other) => panic!("{other}"),
        }
    }
}
