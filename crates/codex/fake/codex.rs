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

/// A question on its own. The prompt is the answer.
fn question(arguments: &[String]) {
    let prompt = std::io::read_to_string(std::io::stdin()).unwrap();
    if prompt == "limit" {
        eprintln!("You've hit your usage limit");
        std::process::exit(1);
    }
    let after = |flag: &str| &arguments[arguments.iter().position(|it| it == flag).unwrap() + 1];
    let _: Value = serde_json::from_str(&std::fs::read_to_string(after("--output-schema")).unwrap()).unwrap();
    assert!(arguments.iter().any(|it| it == "mcp_servers.docs.enabled=false"));
    std::fs::write(after("--output-last-message"), prompt).unwrap();
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.first().map(String::as_str) {
        Some("--version") => return println!("codex-cli 9.8.7"),
        Some("exec") => return question(&arguments),
        _ if arguments.iter().any(|it| it == "mcp") => {
            return println!("{}", json!([{ "name": "docs", "enabled": true }]));
        }
        _ => {}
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
                let credit = |status, at| json!({ "status": status, "expiresAt": at });
                let credits = json!([
                    credit("available", 1_800_000_900),
                    credit("available", 1_800_000_600),
                    credit("redeemed", 1_800_000_300),
                ]);
                answer(json!({
                    "rateLimits": { "limitId": "codex", "primary": primary },
                    "rateLimitResetCredits": { "availableCount": 2, "credits": credits },
                }))
            }
            // The variable names a file. What it holds comes of it, and the keys that were used are kept beside it.
            Some("account/rateLimitResetCredit/consume") => {
                let file = std::path::PathBuf::from(std::env::var_os("RESET").unwrap());
                let mut keys = std::fs::read_to_string(file.with_extension("keys")).unwrap_or_default();
                keys.push_str(params["idempotencyKey"].as_str().unwrap());
                keys.push('\n');
                std::fs::write(file.with_extension("keys"), keys).unwrap();
                match std::fs::read_to_string(file).unwrap().as_str() {
                    "error" => say(json!({ "id": id, "error": { "message": "not now" } })),
                    "end" => return,
                    outcome => answer(json!({ "outcome": outcome })),
                }
            }
            Some("account/read") if std::env::var_os("SET_BY_USER").is_some() => {
                answer(json!({ "account": { "type": "chatgpt", "email": "a@b.org", "planType": "plus" } }));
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
                    "how" => {
                        let set = |it: &str| std::env::var(it).unwrap_or_default();
                        let words = arguments.join(" ");
                        text(&format!("{words} | {} | {}", set("CODEX_HOME"), set("SET_BY_USER")));
                        end("completed");
                    }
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
