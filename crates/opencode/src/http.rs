//! As much HTTP as a server on this computer needs: one connection for each request, answers in JSON, and
//! events that keep coming.

use std::time::Duration;

use anyhow::{Context, Result, bail};
use base64::Engine;
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::sync::mpsc;

/// A server that takes longer than this for anything but a turn has stopped working.
const PATIENCE: Duration = Duration::from_secs(60);
/// Longer answers are refused, so that one cannot take the daemon's memory.
const LONGEST: usize = 64 * 1024 * 1024;

/// Something to ask the server.
#[derive(Debug, Default, PartialEq)]
pub struct Ask {
    /// Its answer comes with the same number.
    pub id: u64,
    pub method: &'static str,
    pub path: String,
    pub body: Option<Value>,
    /// Its answer may take as long as a turn, so what follows does not wait for it.
    pub apart: bool,
}

/// Where a server listens, and what it wants to see from whoever asks.
#[derive(Clone)]
pub struct Place {
    address: String,
    authorization: String,
}

impl Place {
    /// `address` is host and port.
    pub fn new(address: &str, password: &str) -> Self {
        let login = base64::engine::general_purpose::STANDARD.encode(format!("opencode:{password}"));
        Self { address: address.into(), authorization: format!("Basic {login}") }
    }

    /// The answer, or why there is none, in the server's words.
    pub async fn ask(&self, ask: &Ask) -> Result<Value, String> {
        let answer = async {
            let mut answer = self.request(ask.method, &ask.path, ask.body.as_ref()).await?;
            let mut body = Vec::new();
            while let Some(part) = answer.part().await? {
                if body.len() + part.len() > LONGEST {
                    bail!("the answer is too long");
                }
                body.extend(part);
            }
            anyhow::Ok((answer.status, serde_json::from_slice(&body).unwrap_or(Value::Null)))
        };
        let answer = if ask.apart {
            answer.await
        } else {
            let late = || Err(anyhow::anyhow!("OpenCode takes too long to answer"));
            tokio::time::timeout(PATIENCE, answer).await.unwrap_or_else(|_| late())
        };
        match answer {
            Ok((200..=299, body)) => Ok(body),
            Ok((status, body)) => {
                let said = body["message"].as_str().filter(|it| !it.is_empty());
                Err(said.map_or_else(|| format!("OpenCode answered with status {status}"), str::to_owned))
            }
            Err(error) => Err(format!("{error:#}")),
        }
    }

    /// Passes on what the server tells, until it stops or nobody listens.
    pub async fn events(&self, path: &str, said: mpsc::Sender<Value>) -> Result<()> {
        let mut answer = self.request("GET", path, None).await?;
        if answer.status != 200 {
            bail!("OpenCode answered with status {}", answer.status);
        }
        let mut open = Vec::new();
        while let Some(part) = answer.part().await? {
            open.extend(part);
            if open.len() > LONGEST {
                bail!("an event is too long");
            }
            while let Some(end) = open.iter().position(|it| *it == b'\n') {
                let line: Vec<u8> = open.drain(..=end).collect();
                let Some(data) = line.strip_prefix(b"data:") else { continue };
                if let Ok(event) = serde_json::from_slice(data)
                    && said.send(event).await.is_err()
                {
                    return Ok(());
                }
            }
        }
        Ok(())
    }

    async fn request(&self, method: &str, path: &str, body: Option<&Value>) -> Result<Answer> {
        let mut stream = TcpStream::connect(&self.address).await.context("OpenCode cannot be reached")?;
        let body = body.map(Value::to_string).unwrap_or_default();
        let kind = if body.is_empty() { "" } else { "Content-Type: application/json\r\n" };
        let head = format!(
            "{method} {path} HTTP/1.1\r\nHost: {}\r\nAuthorization: {}\r\n{kind}Content-Length: {}\r\n\
             Connection: close\r\n\r\n",
            self.address,
            self.authorization,
            body.len()
        );
        stream.write_all(format!("{head}{body}").as_bytes()).await?;
        Answer::read(BufReader::new(stream)).await
    }
}

/// How the end of an answer is known.
enum Left {
    Chunks,
    Bytes(usize),
    /// When the server hangs up.
    Open,
}

struct Answer {
    status: u16,
    stream: BufReader<TcpStream>,
    left: Left,
}

impl Answer {
    async fn read(mut stream: BufReader<TcpStream>) -> Result<Self> {
        let first = line(&mut stream).await?;
        let status = first.split_whitespace().nth(1).and_then(|it| it.parse().ok());
        let status = status.context("OpenCode does not speak HTTP")?;
        let mut left = if matches!(status, 204 | 304) { Left::Bytes(0) } else { Left::Open };
        loop {
            let header = line(&mut stream).await?;
            if header.is_empty() {
                return Ok(Self { status, stream, left });
            }
            let (name, value) = header.split_once(':').unwrap_or_default();
            if name.eq_ignore_ascii_case("content-length") {
                left = Left::Bytes(value.trim().parse()?);
            } else if name.eq_ignore_ascii_case("transfer-encoding") {
                left = Left::Chunks;
            }
        }
    }

    /// The next part of the body.
    async fn part(&mut self) -> Result<Option<Vec<u8>>> {
        let most = match &mut self.left {
            Left::Bytes(0) => return Ok(None),
            Left::Bytes(left) => *left,
            Left::Open => usize::MAX,
            Left::Chunks => {
                let size = line(&mut self.stream).await?;
                let size = size.split(';').next().unwrap_or_default().trim();
                let size = usize::from_str_radix(size, 16).context("OpenCode does not speak HTTP")?;
                if size == 0 {
                    return Ok(None);
                }
                if size > LONGEST {
                    bail!("the answer is too long");
                }
                let mut part = vec![0; size];
                self.stream.read_exact(&mut part).await?;
                line(&mut self.stream).await?;
                return Ok(Some(part));
            }
        };
        let mut part = vec![0; most.min(64 * 1024)];
        let read = self.stream.read(&mut part).await?;
        part.truncate(read);
        if let Left::Bytes(left) = &mut self.left {
            if read == 0 {
                bail!("the answer was cut off");
            }
            *left -= read;
        }
        Ok((read > 0).then_some(part))
    }
}

async fn line(stream: &mut BufReader<TcpStream>) -> Result<String> {
    let mut line = String::new();
    // Nothing sends a header this long.
    if (&mut *stream).take(64 * 1024).read_line(&mut line).await? == 0 {
        bail!("OpenCode hung up");
    }
    Ok(line.trim_end().to_owned())
}

/// A part of an address, with everything written out that means something there.
pub fn escape(text: &str, keep: &str) -> String {
    let mut escaped = String::new();
    for byte in text.bytes() {
        let letter = char::from(byte);
        if letter.is_ascii_alphanumeric() || "-_.~".contains(letter) || keep.contains(letter) {
            escaped.push(letter);
        } else {
            escaped.push_str(&format!("%{byte:02X}"));
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Says `answer` to whoever asks first, and returns what was asked.
    async fn once(answer: &'static str) -> (Place, tokio::task::JoinHandle<String>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let place = Place::new(&listener.local_addr().unwrap().to_string(), "secret");
        let asked = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut asked = vec![0; 4096];
            let read = stream.read(&mut asked).await.unwrap();
            stream.write_all(answer.as_bytes()).await.unwrap();
            String::from_utf8_lossy(&asked[..read]).into_owned()
        });
        (place, asked)
    }

    fn ask(body: Option<Value>) -> Ask {
        Ask { method: "POST", path: "/a".into(), body, ..Ask::default() }
    }

    #[tokio::test]
    async fn an_answer_ends_where_it_says() {
        let (place, asked) = once("HTTP/1.1 200 OK\r\ncontent-length: 7\r\n\r\n{\"a\":1}and more").await;
        assert_eq!(place.ask(&ask(Some(serde_json::json!({ "b": "ü" })))).await.unwrap()["a"], 1);
        let asked = asked.await.unwrap();
        assert!(asked.starts_with("POST /a HTTP/1.1\r\n"));
        assert!(asked.contains("Authorization: Basic b3BlbmNvZGU6c2VjcmV0\r\n"));
        assert!(asked.contains("Content-Length: 10\r\n") && asked.ends_with("{\"b\":\"ü\"}"));
        let (place, _) =
            once("HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\n{\"a\r\n4\r\n\":2}\r\n0\r\n\r\n")
                .await;
        assert_eq!(place.ask(&ask(None)).await.unwrap()["a"], 2);
        let (place, _) = once("HTTP/1.1 204 No Content\r\n\r\n").await;
        assert_eq!(place.ask(&ask(None)).await.unwrap(), Value::Null);
    }

    #[tokio::test]
    async fn a_refusal_comes_in_the_servers_words() {
        let (place, _) = once("HTTP/1.1 404 Not Found\r\n\r\n{\"message\":\"no such session\"}").await;
        assert_eq!(place.ask(&ask(None)).await.unwrap_err(), "no such session");
        let (place, _) = once("HTTP/1.1 401 Unauthorized\r\ncontent-length: 0\r\n\r\n").await;
        assert_eq!(place.ask(&ask(None)).await.unwrap_err(), "OpenCode answered with status 401");
        let (place, _) = once("HTTP/1.1 200 OK\r\ncontent-length: 9\r\n\r\n{}").await;
        assert_eq!(place.ask(&ask(None)).await.unwrap_err(), "the answer was cut off");
    }

    #[tokio::test]
    async fn events_may_come_in_pieces() {
        let answer = "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n\
            c\r\n: heartbeat\n\r\n9\r\n\ndata: {\"\r\n10\r\na\":1}\n\ndata: {}\n\r\n0\r\n\r\n";
        let (place, _) = once(answer).await;
        let (said, mut heard) = mpsc::channel(4);
        place.events("/e", said).await.unwrap();
        assert_eq!(heard.recv().await.unwrap()["a"], 1);
        assert_eq!(heard.recv().await.unwrap(), serde_json::json!({}));
        assert!(heard.recv().await.is_none());
    }

    #[test]
    fn paths_are_written_out() {
        assert_eq!(escape("/a b/ü#1.png", "/"), "/a%20b/%C3%BC%231.png");
    }
}
