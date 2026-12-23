//! Behaves like fx, Kiro and an Antigravity without a login, as far as the tests need it. Its message says what to do.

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
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match arguments[..] {
        ["--version"] => return println!("fake 1.2.3"),
        ["status", ..] => {
            let backend = std::env::var("FX_PROVIDER").unwrap_or_else(|_| "gateway".into());
            let auth = if backend == "gateway" { "key" } else { "missing" };
            let status = json!({ "auth": auth, "model": "two", "model_source": "Vercel AI Gateway",
                "modes": [{ "id": "ask" }, { "id": "full-access" }] });
            return println!("{status}");
        }
        ["models", ..] => return println!("{}", json!({ "ids": ["one", "two"] })),
        ["whoami", ..] => {
            println!("{}", json!({ "account": null }));
            std::process::exit(1);
        }
        ["acp", ..] => {}
        _ => panic!("{arguments:?}"),
    }
    // One that wants a login first, and signs in by itself or in a terminal.
    let mut locked = arguments.contains(&"locked");
    let names_models = locked || arguments.contains(&"models") || arguments.contains(&"keeps");
    // One that keeps sessions and can be asked about them.
    let keeps = arguments.contains(&"keeps");
    let mut prompt = Value::Null;
    for line in std::io::stdin().lock().lines() {
        let line: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let (id, params) = (&line["id"], &line["params"]);
        let answer = |result: Value| say(json!({ "id": id, "result": result }));
        let end =
            |prompt: &Value, reason: &str| say(json!({ "id": prompt, "result": { "stopReason": reason } }));
        match line["method"].as_str() {
            Some("initialize") => {
                let ways = json!([{ "id": "shell", "type": "terminal", "args": ["login"] }, { "id": "web" }]);
                let abilities = json!({ "loadSession": true, "_meta": { "fx": { "steering": true } } });
                let ways = if names_models { ways } else { Value::Null };
                let abilities = if keeps {
                    let sessions = json!({ "list": {}, "delete": {} });
                    json!({ "loadSession": true, "sessionCapabilities": sessions, "auth": { "logout": {} } })
                } else {
                    abilities
                };
                answer(json!({ "agentCapabilities": abilities, "authMethods": ways }));
            }
            Some("session/new") if locked => {
                say(json!({ "id": id, "error": { "code": -32000, "message": "sign in first" } }));
            }
            Some("session/new") if names_models => {
                let models = json!([{ "value": "sail", "name": "Sail" }, { "value": "row", "name": "Row" }]);
                let models = json!([{ "id": "model", "category": "model", "currentValue": "sail", "options": models }]);
                answer(json!({ "sessionId": "s", "configOptions": models }));
            }
            Some("session/new") => {
                let modes = json!([{ "value": "ask" }, { "value": "full-access" }]);
                let modes = json!([{ "id": "mode", "currentValue": "ask", "options": modes }]);
                answer(json!({ "sessionId": "s", "configOptions": modes }));
            }
            Some("session/list") if locked => {
                say(json!({ "id": id, "error": { "code": -32000, "message": "sign in first" } }));
            }
            Some("session/list") if params["cursor"] == "more" => {
                answer(json!({ "sessions": [{ "sessionId": "second", "cwd": params["cwd"] }] }));
            }
            Some("session/list") => {
                let first = json!({ "sessionId": "first", "cwd": params["cwd"], "title": "Paint the hull",
                    "updatedAt": "2026-12-20T10:00:00Z" });
                answer(json!({ "sessions": [first], "nextCursor": "more" }));
            }
            Some("session/load") if keeps && params["sessionId"] == "first" => {
                say(json!({ "id": "own", "method": "fs/read_text_file", "params": {} }));
                for (who, words) in [("user", "Paint it"), ("agent", "It is "), ("agent", "blue.")] {
                    let content = json!({ "type": "text", "text": words });
                    let update =
                        json!({ "sessionUpdate": format!("{who}_message_chunk"), "content": content });
                    say(
                        json!({ "method": "session/update", "params": { "sessionId": "first", "update": update } }),
                    );
                }
                answer(json!({}));
            }
            Some("session/delete") if keeps && params["sessionId"] == "gone" => {
                say(json!({ "id": id, "error": { "code": -32002, "message": "no such session" } }));
            }
            Some("session/delete") if keeps => answer(json!({})),
            Some("logout") => answer(json!({})),
            Some("session/load") => say(json!({ "id": id, "error": { "message": "no such session" } })),
            Some("session/set_config_option") => answer(json!({})),
            Some("authenticate") if locked => {
                assert_eq!(params["methodId"], "web");
                locked = false;
                answer(json!({}));
            }
            Some("authenticate") => println!("Open the following link to authenticate the ACP server: x"),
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
                    words => {
                        text(words);
                        end(&prompt, "end_turn");
                    }
                }
            }
            None if line["error"].is_object() => {}
            None => {
                text(line["result"]["outcome"]["optionId"].as_str().unwrap());
                end(&prompt, "end_turn");
            }
            Some(other) => panic!("{other}"),
        }
    }
}
