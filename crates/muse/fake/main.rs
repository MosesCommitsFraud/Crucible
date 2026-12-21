//! Behaves like `muse serve`, as far as the tests need it. Its message says what to do.

#![allow(clippy::unwrap_used)]

use std::io::{BufRead, Write};

use serde_json::{Value, json};

fn say(line: Value) {
    let mut out = std::io::stdout().lock();
    writeln!(out, "{line}").unwrap();
    out.flush().unwrap();
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    assert_eq!(std::env::var("MUSE_NO_AUTO_UPDATE").as_deref(), Ok("1"));
    if arguments == ["--version"] {
        return println!("muse 1.4.3");
    }
    assert_eq!(arguments[0], "serve");
    let mut session = Value::Null;
    let mut turn = Value::Null;
    let mut greeted = false;
    for line in std::io::stdin().lock().lines() {
        let line: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let (method, params) = (line["method"].as_str().unwrap_or_default(), &line["params"]);
        let answer = |result: Value| say(json!({ "jsonrpc": "2.0", "id": line["id"], "result": result }));
        let refuse = |message: &str| {
            say(
                json!({ "jsonrpc": "2.0", "id": line["id"], "error": { "code": -32000, "message": message } }),
            );
        };
        let tell = |method: &str, mut params: Value| {
            params["sessionId"] = session.clone();
            say(json!({ "jsonrpc": "2.0", "method": method, "params": params }));
        };
        let end =
            |turn: &Value, how: &str| tell("turn/completed", json!({ "turnId": turn, "terminal": how }));
        let write = |turn: &Value, words: &str| {
            let item = json!({ "itemId": words, "kind": "agentMessage", "turnId": turn, "revision": 1,
                "status": "completed", "text": words });
            tell("item/completed", json!({ "item": item }));
        };
        match method {
            "initialize" => {
                answer(
                    json!({ "schema": { "version": 1 }, "grantedCapabilities": params["capabilities"]["requestedCapabilities"] }),
                );
            }
            "initialized" => greeted = true,
            _ if !greeted => refuse("not initialized"),
            "model/list" => {
                assert!(arguments.iter().any(|it| it == "--no-session-log"));
                let model = json!({ "modelId": "muse-spark-1.3", "displayLabel": "muse-spark-1.3",
                    "providerId": "meta", "isDefault": true, "variants": ["low", "high"] });
                answer(json!({ "providerId": "meta", "models": [model] }));
            }
            "session/start" => {
                session = params["sessionId"].clone();
                answer(json!({ "session": { "sessionId": session, "modelId": params["modelId"] } }));
            }
            "session/resume" => refuse("Session not found"),
            "skill/list" => answer(json!({ "skills": [] })),
            "turn/start" => {
                turn = params["commandId"].clone();
                answer(json!({ "turnId": turn, "disposition": "started" }));
                tell("turn/started", json!({ "turnId": turn }));
                match params["input"][0]["text"].as_str().unwrap() {
                    "ask" => {
                        let choice = |id: &str, decision: &str| json!({ "choiceId": id, "decision": decision, "scope": "once" });
                        let asked = json!({ "sessionId": session, "approvalId": "a", "turnId": turn, "toolName": "bash",
                            "currentRequirementId": { "approvalId": "a", "sourceIndex": 0 },
                            "availableChoices": [choice("yes", "approved"), choice("no", "abort")],
                            "subject": { "kind": "shell", "command": "ls" } });
                        say(
                            json!({ "jsonrpc": "2.0", "id": 7, "method": "approval/request", "params": asked }),
                        );
                    }
                    "hang" => {}
                    "die" => {
                        eprintln!("out of memory");
                        std::process::exit(3);
                    }
                    words => {
                        write(&turn, words);
                        end(&turn, "completed");
                    }
                }
            }
            "approval/decide" => {
                answer(json!({ "status": "accepted" }));
                write(&turn, params["choiceId"].as_str().unwrap());
                end(&turn, "completed");
            }
            "turn/interrupt" => {
                answer(json!({ "status": "accepted" }));
                end(&params["turnId"], "cancelled");
            }
            _ => {}
        }
    }
}
