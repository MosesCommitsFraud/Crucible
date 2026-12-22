//! A small server that stands in for one of those that are asked over HTTP.

#![allow(clippy::unwrap_used, dead_code)]

use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

pub struct Server {
    /// Its address, without a path.
    pub base: String,
    asked: Arc<Mutex<Vec<(String, Value)>>>,
}

impl Server {
    /// Knows an answer to each of these questions, and to no other. `short` makes a question of an address. Everybody
    /// who asks must send `header`. `{base}` in an answer is the address of this server.
    pub async fn new(
        answers: Vec<(String, Value)>,
        header: &'static str,
        short: impl Fn(&str) -> String + Send + 'static,
    ) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let asked = Arc::new(Mutex::new(Vec::new()));
        let (log, own) = (asked.clone(), base.clone());
        tokio::spawn(async move {
            loop {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut said = Vec::new();
                let (head, body) = loop {
                    let mut part = [0; 4096];
                    let length = stream.read(&mut part).await.unwrap();
                    said.extend_from_slice(&part[..length]);
                    let text = String::from_utf8_lossy(&said).into_owned();
                    let Some((head, body)) = text.split_once("\r\n\r\n") else { continue };
                    let length = head.lines().find_map(|it| it.strip_prefix("Content-Length: "));
                    if body.len() >= length.map_or(0, |it| it.parse().unwrap()) {
                        break (head.to_owned(), body.to_owned());
                    }
                };
                assert!(head.contains(header), "{head}");
                let mut line = head.lines().next().unwrap().split(' ');
                let (method, path) = (line.next().unwrap(), line.next().unwrap());
                let body: Value = serde_json::from_str(&body).unwrap_or_default();
                let patches = head.contains("Content-Type: application/json-patch+json");
                assert_eq!(patches, body.is_array(), "{head}");
                let question = match body["query"].as_str().filter(|_| body["variables"].is_object()) {
                    Some(query) => format!("ask {}", about(query)),
                    None => format!("{method} {}", short(path)),
                };
                let answer = answers.iter().find(|it| it.0 == question).map(|it| it.1.clone());
                log.lock().unwrap().push((question.clone(), body));
                let (status, more, said) = match answer {
                    Some(Value::String(said)) => ("200 OK", String::new(), said),
                    Some(said) => match said["leads to"].as_str() {
                        Some(url) => ("307 Moved", format!("Location: {url}\r\n"), String::new()),
                        None => ("200 OK", String::new(), said.to_string()),
                    },
                    None => {
                        let said = format!("nothing at {question}");
                        (
                            "404 Not Found",
                            String::new(),
                            json!({ "message": said, "error": { "message": said } }).to_string(),
                        )
                    }
                };
                let said = said.replace("{base}", &own);
                let length = said.len();
                let answer = format!(
                    "HTTP/1.1 {status}\r\n{more}Content-Length: {length}\r\nConnection: close\r\n\r\n{said}"
                );
                stream.write_all(answer.as_bytes()).await.unwrap();
            }
        });
        Self { base, asked }
    }

    /// What changed something: how, where and with what.
    pub fn changed(&self) -> Vec<(String, Value)> {
        let asked = self.asked.lock().unwrap();
        asked.iter().filter(|it| !it.0.starts_with("GET")).cloned().collect()
    }
}

/// What a question in GraphQL is about, since all go to one address: the first word after its first brace.
fn about(query: &str) -> &str {
    let fields = query.split_once('{').map_or("", |it| it.1);
    fields.split(['(', '{', ' ']).next().unwrap_or_default()
}

pub fn said(asked: &str, said: Value) -> (String, Value) {
    (asked.to_owned(), said)
}
