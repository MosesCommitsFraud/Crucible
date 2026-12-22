//! Behaves like `claude -p` with stream-json, as far as the tests need it. Its message says what to do.

#![allow(clippy::unwrap_used)]

use std::io::{BufRead, Write};

use serde_json::{Value, json};

fn say(line: Value) {
    let mut out = std::io::stdout().lock();
    writeln!(out, "{line}").unwrap();
    out.flush().unwrap();
}

fn text(words: &str) {
    let stream = |event: Value| say(json!({ "type": "stream_event", "event": event }));
    stream(json!({ "type": "message_start", "message": { "id": words } }));
    stream(json!({ "type": "content_block_start", "index": 0, "content_block": { "type": "text" } }));
    let delta = json!({ "type": "text_delta", "text": words });
    stream(json!({ "type": "content_block_delta", "index": 0, "delta": delta }));
    stream(json!({ "type": "content_block_stop", "index": 0 }));
}

fn result(failed: bool, reason: &str) {
    say(json!({ "type": "result", "subtype": "success", "is_error": failed, "terminal_reason": reason }));
}

/// A question on its own. The prompt is the answer.
fn question(arguments: &[String]) {
    let mut prompt = std::io::read_to_string(std::io::stdin()).unwrap();
    if arguments.iter().any(|it| it == "stream-json") {
        let message: Value = serde_json::from_str(&prompt).unwrap();
        let content = message["message"]["content"].as_array().unwrap();
        prompt = content.iter().find_map(|it| it["text"].as_str()).unwrap().to_owned();
    }
    match &*prompt {
        "old" if arguments.iter().any(|it| it == "--no-session-persistence") => {
            eprintln!("error: unknown option '--no-session-persistence'");
            std::process::exit(1);
        }
        "blind" if arguments.iter().any(|it| it == "stream-json") => std::process::exit(1),
        "limit" => {
            say(json!({ "type": "result", "is_error": true, "result": "You've hit your limit" }));
            std::process::exit(1);
        }
        "hang" => std::thread::sleep(std::time::Duration::from_secs(600)),
        _ => say(json!({ "type": "result", "is_error": false, "structured_output": { "title": prompt } })),
    }
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.first().map(String::as_str) {
        Some("--version") => return println!("9.8.7 (Claude Code)"),
        // Another login has a folder of its own.
        Some("auth") => {
            let signed_in = std::env::var_os("CLAUDE_CONFIG_DIR").is_some();
            return println!("{}", json!({ "loggedIn": signed_in }));
        }
        _ => {}
    }
    if arguments.iter().any(|it| it == "--json-schema") {
        return question(&arguments);
    }
    let resumed = arguments.iter().position(|it| it == "--resume").map(|at| arguments[at + 1].clone());
    let session = resumed.unwrap_or_else(|| "fresh".into());
    let mut waiting = None;
    for line in std::io::stdin().lock().lines() {
        let line: Value = serde_json::from_str(&line.unwrap()).unwrap();
        match line["type"].as_str().unwrap() {
            "control_request" if line["request"]["subtype"] == "initialize" => {
                let models = json!([{ "value": "best", "displayName": "Best", "supportsFastMode": true }]);
                let response = json!({ "subtype": "success", "request_id": line["request_id"], "response": { "models": models } });
                say(json!({ "type": "control_response", "response": response }));
            }
            "control_request" if line["request"]["subtype"] == "get_usage" => {
                assert!(arguments.iter().any(|it| it == "--no-session-persistence"));
                let limits = json!({ "rate_limits": { "five_hour": { "utilization": 25 } } });
                let response =
                    json!({ "subtype": "success", "request_id": line["request_id"], "response": limits });
                say(json!({ "type": "control_response", "response": response }));
            }
            "control_request" if line["request"]["subtype"] == "interrupt" => {
                result(true, "aborted_streaming")
            }
            // The command goes on in the background, so the message that waits is read.
            "control_request" if line["request"]["subtype"] == "background_tasks" => {
                let call = &line["request"]["tool_use_id"];
                let response = json!({ "subtype": "success", "request_id": line["request_id"], "response": { "backgrounded": true } });
                say(json!({ "type": "control_response", "response": response }));
                let done =
                    json!([{ "type": "tool_result", "tool_use_id": call, "content": "in the background" }]);
                say(json!({ "type": "user", "message": { "content": done } }));
                say(waiting.take().unwrap());
                text("read");
                result(false, "completed");
            }
            "control_request" => {
                let response =
                    json!({ "subtype": "error", "request_id": line["request_id"], "error": "unknown" });
                say(json!({ "type": "control_response", "response": response }));
            }
            "control_response" => {
                text(line["response"]["response"]["behavior"].as_str().unwrap());
                result(false, "completed");
            }
            _ => {
                say(json!({ "type": "system", "subtype": "init", "session_id": session }));
                match line["message"]["content"][0]["text"].as_str().unwrap() {
                    "ask" => {
                        let request = json!({ "subtype": "can_use_tool", "tool_name": "Bash", "input": { "command": "ls" } });
                        say(json!({ "type": "control_request", "request_id": "r1", "request": request }));
                    }
                    "hang" => text("working"),
                    "long" => {
                        let call = json!({ "type": "tool_use", "id": "c1", "name": "Bash", "input": { "command": "make" } });
                        say(json!({ "type": "assistant", "message": { "id": "m1", "content": [call] } }));
                    }
                    "hurry" => waiting = Some(line),
                    // Started by the agent, so it has to end with it.
                    "child" => {
                        let program = std::env::current_exe().unwrap();
                        let child = std::process::Command::new(program)
                            .stdin(std::process::Stdio::piped())
                            .spawn()
                            .unwrap();
                        text(&child.id().to_string());
                        std::mem::forget(child);
                    }
                    "crash" => {
                        eprintln!("out of memory");
                        std::process::exit(3);
                    }
                    words => {
                        text(words);
                        result(false, "completed");
                    }
                }
            }
        }
    }
}
