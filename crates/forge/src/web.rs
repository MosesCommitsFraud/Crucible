//! Asks a server that has no program of its own to ask it, with `curl`, which every system has.

use std::path::Path;
use std::time::Duration;

use tokio::process::Command;

use crate::run::{Said, Trouble, run_for};

pub struct Asked<'a> {
    pub method: &'a str,
    pub url: &'a str,
    /// Such as `Authorization: token …`.
    pub headers: &'a [String],
    pub body: Option<&'a str>,
}

pub struct Answer {
    pub status: u16,
    pub text: String,
    /// Another server that has it, which was not asked, since it must not see the sign-in.
    pub leads: Option<String>,
    /// What it wants to see from someone who has not signed in.
    pub challenge: Option<String>,
}

/// A renamed project leads to its new place. More than this is a circle.
const HOPS: usize = 3;

/// It may be slow, but not this slow.
const PATIENCE: Duration = Duration::from_secs(20);

/// Follows only what stays on the same server, since the sign-in goes along.
pub async fn send(asked: Asked<'_>) -> Result<Answer, Trouble> {
    send_for(asked, PATIENCE).await
}

/// The same for a server that needs its time.
pub async fn send_for(asked: Asked<'_>, patience: Duration) -> Result<Answer, Trouble> {
    let mut url = asked.url.to_owned();
    let mut hops = 0;
    loop {
        let answer = once(&asked, &url, patience).await?;
        match &answer.leads {
            Some(next) if origin(next) == origin(&url) && hops < HOPS => {
                (url, hops) = (next.clone(), hops + 1)
            }
            _ => return Ok(answer),
        }
    }
}

async fn once(asked: &Asked<'_>, url: &str, patience: Duration) -> Result<Answer, Trouble> {
    let mut command = Command::new("curl");
    // What is asked comes in on the side, since every program can read the arguments.
    command.args(["--disable", "--config", "-"]);
    let config = config(asked, url, patience);
    // It says itself that it took too long, if it can.
    let said = run_for(command, Path::new("."), &config, patience + Duration::from_secs(1)).await?;
    read(said)
}

fn config(asked: &Asked, url: &str, patience: Duration) -> String {
    let mut config = String::from("silent\nshow-error\nproto = \"=http,https\"\n");
    config.push_str(&format!("max-time = {}\n", patience.as_secs()));
    let mut set = |name: &str, value: &str| config.push_str(&format!("{name} = \"{}\"\n", quoted(value)));
    set("url", url);
    set("request", asked.method);
    let head = asked.method == "HEAD";
    // After the answer, on a line of its own.
    set("write-out", "\n%{http_code} %{redirect_url}\n%header{www-authenticate}");
    for header in asked.headers {
        set("header", header);
    }
    if let Some(body) = asked.body {
        if !asked.headers.iter().any(|it| it.starts_with("Content-Type: ")) {
            set("header", "Content-Type: application/json");
        }
        set("data-raw", body);
    }
    if head {
        // Otherwise it waits for a body that never comes.
        config.push_str("head\n");
    }
    config
}

fn quoted(said: &str) -> String {
    let said = said.replace('\\', "\\\\").replace('"', "\\\"");
    said.replace('\n', "\\n").replace('\r', "\\r").replace('\t', "\\t")
}

fn read(said: Said) -> Result<Answer, Trouble> {
    let failed = || Trouble::Failed(said.error.trim().to_owned());
    if !said.fine {
        return Err(failed());
    }
    let (rest, challenge) = said.out.rsplit_once('\n').ok_or_else(failed)?;
    let (text, end) = rest.rsplit_once('\n').ok_or_else(failed)?;
    let (status, next) = end.split_once(' ').unwrap_or((end, ""));
    let status = status.parse().map_err(|_| failed())?;
    let leads = Some(next.to_owned()).filter(|it| !it.is_empty());
    // A `curl` before 7.84 does not know how to say it, and repeats what it was asked.
    let challenge = Some(challenge.trim().to_owned()).filter(|it| !it.is_empty() && !it.starts_with('%'));
    Ok(Answer { status, text: text.to_owned(), leads, challenge })
}

/// The server with its scheme, `https://host`.
pub fn origin(url: &str) -> Option<&str> {
    let start = url.find("://")? + 3;
    let end = url[start..].find(['/', '?', '#']).map_or(url.len(), |it| start + it);
    Some(&url[..end])
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::*;

    /// Answers each request with the next of `answers`, and gives what was asked.
    async fn server(answers: Vec<String>) -> (String, tokio::task::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let task = tokio::spawn(async move {
            let mut asked = Vec::new();
            for answer in answers {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut said = Vec::new();
                loop {
                    let mut part = [0; 4096];
                    let length = stream.read(&mut part).await.unwrap();
                    said.extend_from_slice(&part[..length]);
                    let text = String::from_utf8_lossy(&said).into_owned();
                    let Some((head, body)) = text.split_once("\r\n\r\n") else { continue };
                    let head = head.to_lowercase();
                    let length = head.lines().find_map(|it| it.strip_prefix("content-length: "));
                    if body.len() >= length.map_or(0, |it| it.parse().unwrap()) {
                        break;
                    }
                }
                stream.write_all(answer.as_bytes()).await.unwrap();
                asked.push(String::from_utf8(said).unwrap());
            }
            asked
        });
        (base, task)
    }

    fn answer(status: &str, more: &str, body: &str) -> String {
        format!(
            "HTTP/1.1 {status}\r\n{more}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
    }

    #[tokio::test]
    async fn it_sends_a_body_as_it_is_and_follows_a_rename() {
        let moved = answer("307 Temporary Redirect", "Location: /new\r\n", "");
        let (base, task) = server(vec![moved, answer("201 Created", "", "{\"a\":\n1}")]).await;
        let headers = ["Authorization: token abc".to_owned()];
        let body = r#"{"body":"@file \"quoted\" back\\slash\nnext ü"}"#;
        let url = format!("{base}/old");
        let asked = Asked { method: "POST", url: &url, headers: &headers, body: Some(body) };
        let Ok(answer) = send(asked).await else { panic!("no answer") };
        assert_eq!((answer.status, answer.text.as_str()), (201, "{\"a\":\n1}"));
        let asked = task.await.unwrap();
        assert!(asked[0].starts_with("POST /old ") && asked[1].starts_with("POST /new "));
        for it in &asked {
            assert!(it.contains("Authorization: token abc\r\n") && it.ends_with(body), "{it}");
        }
    }

    #[tokio::test]
    async fn it_does_not_follow_to_another_server() {
        let away = answer("302 Found", "Location: http://127.0.0.1:1/x\r\n", "gone");
        let (base, _task) = server(vec![away]).await;
        let Ok(answer) = send(Asked { method: "GET", url: &base, headers: &[], body: None }).await else {
            panic!("no answer")
        };
        assert_eq!((answer.status, answer.text.as_str()), (302, "gone"));
        assert_eq!(answer.leads.as_deref(), Some("http://127.0.0.1:1/x"));
    }

    #[tokio::test]
    async fn it_says_what_a_server_wants_to_see() {
        let (base, _task) = server(vec![
            answer("401 Unauthorized", "WWW-Authenticate: Bearer realm=\"x\"\r\n", "no\n"),
            answer("405 Method Not Allowed", "", ""),
        ])
        .await;
        let ask = async |method| {
            let answer = send(Asked { method, url: &base, headers: &[], body: None }).await;
            answer.unwrap_or_else(|_| panic!("no answer"))
        };
        let refused = ask("GET").await;
        assert_eq!((refused.status, refused.text.as_str()), (401, "no\n"));
        assert_eq!(refused.challenge.as_deref(), Some("Bearer realm=\"x\""));
        let head = ask("HEAD").await;
        assert_eq!((head.status, head.challenge), (405, None));
    }

    #[test]
    fn a_server_is_told_by_its_scheme_and_its_name() {
        assert_eq!(origin("https://a.b:8/c?d"), Some("https://a.b:8"));
        assert_eq!(origin("https://a.b"), Some("https://a.b"));
        assert_ne!(origin("https://a.b.evil/c"), origin("https://a.b/c"));
        assert_eq!(origin("/c"), None);
    }
}
