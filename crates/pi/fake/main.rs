//! Behaves like Pi in its RPC mode, as far as the tests need it. Its message says what to do.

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
    let given = |name: &str| arguments.iter().position(|it| it == name).map(|at| arguments[at + 1].clone());
    if arguments == ["--version"] {
        return println!("1.0.0");
    }
    assert_eq!(given("--mode").as_deref(), Some("rpc"));
    let looking = arguments.iter().any(|it| it == "--no-session");
    // Without the user's extensions there is one model less.
    let plain = arguments.iter().any(|it| it == "--no-extensions");
    if !looking {
        let extension = std::fs::read_to_string(given("--extension").unwrap()).unwrap();
        assert!(extension.contains("CRUCIBLE_PI") && std::env::var("CRUCIBLE_PI").is_ok());
    }
    if given("--session").as_deref() == Some("gone") {
        eprintln!("No session found matching 'gone'");
        std::process::exit(1);
    }
    let mut model = json!({ "provider": "p", "id": "two", "contextWindow": 100 });
    let mut streaming = false;
    let settle = || {
        say(json!({ "type": "agent_end", "messages": [] }));
        say(json!({ "type": "agent_settled" }));
    };
    for line in std::io::stdin().lock().lines() {
        let line: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let kind = line["type"].as_str().unwrap();
        let answer = |data: Value| {
            say(
                json!({ "type": "response", "id": line["id"], "command": kind, "success": true, "data": data }),
            );
        };
        match kind {
            "get_state" => {
                let file = (!looking).then_some("/sessions/one.jsonl");
                answer(json!({ "model": model, "thinkingLevel": "off", "sessionFile": file,
                    "isStreaming": streaming, "isCompacting": false, "pendingMessageCount": 0 }));
            }
            "get_available_models" => {
                let mut models = vec![json!({ "provider": "p", "id": "one", "name": "One" })];
                models.extend((!plain).then(|| json!({ "provider": "p", "id": "two", "name": "Two" })));
                answer(json!({ "models": models }));
            }
            "get_commands" => answer(json!({ "commands": [] })),
            "get_entries" => answer(json!({ "entries": [], "leafId": "leaf" })),
            "set_model" => {
                model = json!({ "provider": line["provider"], "id": line["modelId"] });
                answer(model.clone());
            }
            "prompt" => {
                answer(json!({ "disposition": "started" }));
                say(json!({ "type": "agent_start" }));
                streaming = true;
                match line["message"].as_str().unwrap() {
                    "ask" => {
                        let about = json!({ "crucible": { "tool": "bash", "input": { "command": "ls" }, "builtin": true } });
                        say(json!({ "type": "extension_ui_request", "id": "q", "method": "confirm",
                            "title": "Crucible", "message": about.to_string() }));
                    }
                    "hang" => {}
                    "die" => {
                        eprintln!("out of memory");
                        std::process::exit(3);
                    }
                    words => {
                        write(if words == "model" { model["id"].as_str().unwrap() } else { words });
                        streaming = false;
                        settle();
                    }
                }
            }
            "extension_ui_response" => {
                write(if line["confirmed"] == true { "yes" } else { "no" });
                streaming = false;
                settle();
            }
            "abort" => {
                streaming = false;
                settle();
                answer(Value::Null);
            }
            _ => answer(Value::Null),
        }
    }
}

fn write(words: &str) {
    let piece = json!({ "type": "text_delta", "contentIndex": 0, "delta": words });
    say(json!({ "type": "message_update", "assistantMessageEvent": piece }));
    let content = json!([{ "type": "text", "text": words }]);
    say(
        json!({ "type": "message_end", "message": { "role": "assistant", "content": content, "stopReason": "stop" } }),
    );
}
