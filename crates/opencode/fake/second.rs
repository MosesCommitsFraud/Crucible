//! Behaves like the server of OpenCode 2, as far as the tests need it. Its message says what to do.

#![allow(clippy::unwrap_used)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

const SESSION: &str = "ses_1";

/// What was set for the commands of the session.
static ENVIRONMENT: Mutex<Value> = Mutex::new(Value::Null);

/// Whoever listens to the events.
type Listeners = Arc<Mutex<Vec<TcpStream>>>;

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--version") {
        return println!("2.9.8");
    }
    assert_eq!(std::env::args().nth(1).as_deref(), Some("serve"));
    let password = std::env::var("OPENCODE_PASSWORD").unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    println!("server listening on http://{}", listener.local_addr().unwrap());
    let listeners = Listeners::default();
    for stream in listener.incoming() {
        let (listeners, password) = (listeners.clone(), password.clone());
        std::thread::spawn(move || serve(stream.unwrap(), &listeners, &password));
    }
}

fn chunk(stream: &mut TcpStream, text: &str) -> bool {
    write!(stream, "{:x}\r\n{text}\r\n", text.len()).and_then(|()| stream.flush()).is_ok()
}

fn tell(listeners: &Listeners, kind: &str, mut data: Value) {
    if data["sessionID"].is_null() {
        data["sessionID"] = SESSION.into();
    }
    let event = format!("data: {}\n\n", json!({ "id": "evt_1", "type": kind, "data": data }));
    listeners.lock().unwrap().retain_mut(|it| chunk(it, &event));
}

fn say(listeners: &Listeners, words: &str) {
    let part = json!({ "assistantMessageID": "msg_a", "ordinal": 0, "delta": words, "text": words });
    tell(listeners, "session.step.started", json!({ "assistantMessageID": "msg_a", "model": {} }));
    tell(listeners, "session.text.delta", part.clone());
    tell(listeners, "session.text.ended", part);
}

fn serve(mut stream: TcpStream, listeners: &Listeners, password: &str) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    let mut words = line.split_whitespace().map(str::to_owned);
    let (method, path) = (words.next().unwrap(), words.next().unwrap());
    let (mut length, mut login) = (0, false);
    loop {
        let mut header = String::new();
        reader.read_line(&mut header).unwrap();
        if header.trim().is_empty() {
            break;
        }
        let (name, value) = header.trim().split_once(": ").unwrap();
        match name {
            "Content-Length" => length = value.parse().unwrap(),
            "Authorization" => {
                use base64::Engine;
                let given = base64::engine::general_purpose::STANDARD;
                let given = given.decode(value.strip_prefix("Basic ").unwrap()).unwrap();
                login = given == format!("opencode:{password}").into_bytes();
            }
            _ => {}
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).unwrap();
    let body: Value = serde_json::from_slice(&body).unwrap_or_default();
    if !login {
        return answer(&mut stream, 401, &json!({}));
    }
    if path == "/api/event" {
        write!(stream, "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n").unwrap();
        listeners.lock().unwrap().push(stream);
        return tell(listeners, "server.connected", json!({}));
    }
    let (status, said) = handle(&method, path.split('?').next().unwrap(), &body, listeners);
    answer(&mut stream, status, &said);
}

fn answer(stream: &mut TcpStream, status: u16, body: &Value) {
    let body = if status == 204 { String::new() } else { body.to_string() };
    write!(stream, "HTTP/1.1 {status} Any\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
}

fn handle(method: &str, path: &str, body: &Value, listeners: &Listeners) -> (u16, Value) {
    let session = || json!({ "data": { "id": SESSION, "location": { "directory": std::env::temp_dir() } } });
    let end = || tell(listeners, "session.execution.succeeded", json!({}));
    match (method, path.strip_prefix("/api/").unwrap()) {
        ("GET", "model") => {
            let model = json!({ "providerID": "some", "id": "model", "name": "Some Model",
                "capabilities": { "input": ["text", "image"] }, "variants": [{ "id": "high" }],
                "limit": { "context": 1000 } });
            (200, json!({ "data": [model] }))
        }
        ("GET", "model/default") => (200, json!({ "data": Value::Null })),
        ("GET", "command" | "skill" | "mcp") => (200, json!({ "data": [] })),
        ("POST", "session") | ("GET", "session/ses_1") => (200, session()),
        ("GET", _) => (404, json!({ "message": "no such session" })),
        ("PUT", "session/ses_1/environment") => {
            *ENVIRONMENT.lock().unwrap() = body["variables"].clone();
            (204, Value::Null)
        }
        ("PUT" | "PATCH", _) | ("DELETE", "session/ses_1") => (204, Value::Null),
        ("POST", "session/ses_1/prompt") => {
            let words = body["text"].as_str().unwrap().to_owned();
            if words == "crash" {
                eprintln!("out of memory");
                std::process::exit(3);
            }
            tell(listeners, "session.execution.started", json!({}));
            tell(listeners, "session.inbox.delivered", json!({ "inboxID": body["id"] }));
            match &*words {
                "hang" => {}
                "ask" => {
                    let asked = json!({ "id": "per_1", "action": "shell", "resources": ["ls"] });
                    tell(listeners, "permission.asked", asked);
                }
                "question" => {
                    let field = json!({ "key": "k", "type": "string", "title": "Which?",
                        "options": [{ "value": "v", "label": "This one" }] });
                    let form = json!({ "id": "frm_1", "sessionID": SESSION, "title": "Question", "fields": [field] });
                    tell(listeners, "form.created", json!({ "form": form }));
                }
                // The variable with this name that the server has, and what its commands get.
                name if name.starts_with("FAKE_") => {
                    let own = std::env::var(name).unwrap_or_default();
                    let around = ENVIRONMENT.lock().unwrap().clone();
                    let [name, thread, password] =
                        [name, "CRUCIBLE_THREAD", "OPENCODE_PASSWORD"].map(|it| &around[it]);
                    say(listeners, &format!("{own} {name} {thread} {password}"));
                    end();
                }
                words => {
                    say(listeners, words);
                    end();
                }
            }
            (200, json!({ "data": {} }))
        }
        ("POST", "session/ses_1/interrupt") => {
            tell(listeners, "session.execution.interrupted", json!({ "reason": "user" }));
            (200, json!({ "interrupted": true }))
        }
        ("POST", "session/ses_1/synthetic") => (200, json!({ "data": {} })),
        ("POST", "session/ses_1/permission/per_1/reply") => {
            say(listeners, body["message"].as_str().unwrap_or("yes"));
            end();
            (204, Value::Null)
        }
        ("POST", "session/ses_1/form/frm_1/reply") => {
            say(listeners, body["answer"]["k"].as_str().unwrap());
            end();
            (204, Value::Null)
        }
        (method, path) => panic!("{method} {path}"),
    }
}
