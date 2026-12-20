//! Behaves like `codex app-server`, as far as the tests need it. Its message says what to do.

#![allow(clippy::unwrap_used)]

use std::io::{BufRead, Write};

use serde_json::{Value, json};

fn say(line: Value) {
    let mut out = std::io::stdout().lock();
    writeln!(out, "{line}").unwrap();
    out.flush().unwrap();
}

fn note(method: &str, mut params: Value) {
    params["threadId"] = "t".into();
    say(json!({ "method": method, "params": params }));
}

fn text(words: &str) {
    let item = |text: &str| json!({ "item": { "id": "m", "type": "agentMessage", "text": text } });
    note("item/started", item(""));
    note("item/agentMessage/delta", json!({ "itemId": "m", "delta": words }));
    note("item/completed", item(words));
}

fn end(status: &str) {
    note("turn/completed", json!({ "turn": { "id": "u", "status": status } }));
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--version") {
        return println!("codex-cli 9.8.7");
    }
    for line in std::io::stdin().lock().lines() {
        let line: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let (id, params) = (&line["id"], &line["params"]);
        let answer = |result: Value| say(json!({ "id": id, "result": result }));
        match line["method"].as_str() {
            Some("initialize") => answer(json!({ "userAgent": "fake" })),
            Some("initialized") => {}
            Some("model/list") => {
                let effort = json!([{ "reasoningEffort": "huge" }]);
                let best = json!({ "id": "best", "displayName": "Best", "isDefault": true, "supportedReasoningEfforts": effort });
                let hidden = json!({ "id": "old", "displayName": "Old", "hidden": true });
                answer(json!({ "data": [best, hidden] }));
            }
            Some("skills/list" | "mcpServerStatus/list") => answer(json!({ "data": [] })),
            Some("account/rateLimits/read") => {
                let primary =
                    json!({ "usedPercent": 25, "windowDurationMins": 300, "resetsAt": 1_800_000_000 });
                answer(json!({ "rateLimits": { "limitId": "codex", "primary": primary } }))
            }
            Some("account/read") => answer(json!({ "account": null, "requiresOpenaiAuth": true })),
            Some("thread/start") => answer(json!({ "thread": { "id": "t" } })),
            Some("thread/resume") => say(json!({ "id": id, "error": { "message": "no such thread" } })),
            Some("turn/interrupt") => {
                answer(json!({}));
                end("interrupted");
            }
            Some("turn/start") => {
                answer(json!({ "turn": { "id": "u" } }));
                note("turn/started", json!({ "turn": { "id": "u" } }));
                match params["input"][0]["text"].as_str().unwrap() {
                    "ask" => {
                        let params = json!({ "threadId": "t", "command": "ls" });
                        say(
                            json!({ "id": 0, "method": "item/commandExecution/requestApproval", "params": params }),
                        );
                    }
                    "hang" => {}
                    "crash" => {
                        eprintln!("out of memory");
                        std::process::exit(3);
                    }
                    words => {
                        text(words);
                        end("completed");
                    }
                }
            }
            None => {
                text(line["result"]["decision"].as_str().unwrap());
                end("completed");
            }
            Some(other) => panic!("{other}"),
        }
    }
}
