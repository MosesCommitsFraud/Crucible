//! A Chromium without a window, driven over the DevTools protocol (CDP). The window shows its pictures and sends back
//! the mouse and the keys, so there is one way for this computer, a server and the agents alike.
//!
//! So far this is what spike S4 measures with: how soon a press shows in a picture, and how sharp the pictures are.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use base64::Engine;
use futures_util::stream::SplitSink;
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio::process::{Child, Command};
use tokio::sync::{Mutex, mpsc, oneshot};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

type Socket = SplitSink<WebSocketStream<MaybeTlsStream<TcpStream>>, Message>;
type Waiting = Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value>>>>>;

/// How long Chromium may take to start and to answer.
const PATIENCE: Duration = Duration::from_secs(20);

/// A Chromium that is installed here: the one named in `CRUCIBLE_CHROMIUM`, else one in its usual place or on the
/// path. Crucible does not download one by itself.
pub fn find() -> Option<PathBuf> {
    if let Some(named) = std::env::var_os("CRUCIBLE_CHROMIUM") {
        return Some(PathBuf::from(named)).filter(|it| it.is_file());
    }
    let usual: &[&str] = if cfg!(windows) {
        &[
            r"C:\Program Files\Google\Chrome\Application\chrome.exe",
            r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
            r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
            r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
        ]
    } else if cfg!(target_os = "macos") {
        &[
            "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
            "/Applications/Chromium.app/Contents/MacOS/Chromium",
            "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
        ]
    } else {
        &[]
    };
    let named = ["chromium", "chromium-browser", "google-chrome", "google-chrome-stable", "chrome", "msedge"];
    let on_path =
        std::env::var_os("PATH").into_iter().flat_map(|it| std::env::split_paths(&it).collect::<Vec<_>>());
    let on_path = on_path.flat_map(|folder| {
        named
            .iter()
            .map(move |name| folder.join(if cfg!(windows) { format!("{name}.exe") } else { (*name).into() }))
    });
    usual.iter().map(PathBuf::from).chain(on_path).find(|it| it.is_file())
}

/// Something Chromium tells without being asked, such as a new picture.
#[derive(Debug)]
pub struct Event {
    pub method: String,
    pub params: Value,
    /// The page it is about.
    pub session: Option<String>,
}

/// A running Chromium with a profile of its own, which goes with it.
pub struct Browser {
    child: Child,
    socket: Arc<Mutex<Socket>>,
    waiting: Waiting,
    events: mpsc::UnboundedReceiver<Event>,
    next: AtomicU64,
    _profile: tempfile::TempDir,
}

impl Browser {
    /// Starts `program` without a window, with an empty profile, drawing `scale` pixels to a point as the screen of
    /// the window does. Only then are its pictures sharp: the emulated scale of a page does not reach them.
    pub async fn launch(program: &Path, scale: f64) -> Result<Self> {
        let profile = tempfile::tempdir()?;
        let child = Command::new(program)
            .args([
                "--headless=new",
                "--remote-debugging-port=0",
                "--no-first-run",
                "--no-default-browser-check",
            ])
            .args([
                "--disable-extensions",
                "--disable-background-networking",
                "--disable-sync",
                "--mute-audio",
            ])
            .arg(format!("--user-data-dir={}", profile.path().display()))
            .arg(format!("--force-device-scale-factor={scale}"))
            .arg("about:blank")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .with_context(|| format!("could not start {}", program.display()))?;
        // Chromium writes the port it took and the path of the browser into this file once it listens.
        let written = profile.path().join("DevToolsActivePort");
        let started = Instant::now();
        let address = loop {
            if let Ok(text) = std::fs::read_to_string(&written)
                && let [port, path, ..] = text.lines().collect::<Vec<_>>()[..]
            {
                break format!("ws://127.0.0.1:{port}{path}");
            }
            if started.elapsed() > PATIENCE {
                bail!("{} did not open its port for the DevTools", program.display());
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        };
        let (stream, _) =
            tokio_tungstenite::connect_async(address).await.context("could not reach the DevTools")?;
        let (socket, mut incoming) = stream.split();
        let waiting: Waiting = Arc::default();
        let (tell, events) = mpsc::unbounded_channel();
        let answered = waiting.clone();
        tokio::spawn(async move {
            while let Some(Ok(message)) = incoming.next().await {
                let Message::Text(text) = message else { continue };
                let Ok(mut said) = serde_json::from_str::<Value>(&text) else { continue };
                if let Some(id) = said.get("id").and_then(Value::as_u64) {
                    let answer = match said.get("error") {
                        Some(error) => Err(anyhow!("{error}")),
                        None => Ok(said["result"].take()),
                    };
                    if let Some(waiting) = answered.lock().await.remove(&id) {
                        let _ = waiting.send(answer);
                    }
                } else if let Some(method) = said["method"].as_str() {
                    let session = said["sessionId"].as_str().map(str::to_owned);
                    let event = Event { method: method.to_owned(), params: said["params"].take(), session };
                    if tell.send(event).is_err() {
                        break;
                    }
                }
            }
        });
        Ok(Self {
            child,
            socket: Arc::new(Mutex::new(socket)),
            waiting,
            events,
            next: AtomicU64::new(1),
            _profile: profile,
        })
    }

    /// Asks Chromium, or one of its pages by its `session`, and waits for the answer.
    pub async fn call(&self, session: Option<&str>, method: &str, params: Value) -> Result<Value> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let mut message = json!({ "id": id, "method": method, "params": params });
        if let Some(session) = session {
            message["sessionId"] = session.into();
        }
        let (answer, answered) = oneshot::channel();
        self.waiting.lock().await.insert(id, answer);
        self.socket.lock().await.send(Message::Text(message.to_string().into())).await?;
        tokio::time::timeout(PATIENCE, answered)
            .await
            .with_context(|| format!("no answer to {method}"))?
            .context("the browser went away")?
    }

    /// The next thing Chromium tells, or `None` once it is gone.
    pub async fn event(&mut self) -> Option<Event> {
        self.events.recv().await
    }

    /// A new page of `width` × `height` points, drawn at `scale` pixels to a point. Returns its session.
    pub async fn page(&self, width: u32, height: u32, scale: f64) -> Result<String> {
        let target = self.call(None, "Target.createTarget", json!({ "url": "about:blank" })).await?;
        let attached = self
            .call(None, "Target.attachToTarget", json!({ "targetId": target["targetId"], "flatten": true }))
            .await?;
        let session = attached["sessionId"].as_str().context("no session for the page")?.to_owned();
        let size = json!({ "width": width, "height": height, "deviceScaleFactor": scale, "mobile": false });
        self.call(Some(&session), "Emulation.setDeviceMetricsOverride", size).await?;
        self.call(Some(&session), "Page.enable", json!({})).await?;
        Ok(session)
    }

    /// Ends Chromium and waits for it.
    pub async fn close(mut self) {
        let _ = self.call(None, "Browser.close", json!({})).await;
        if tokio::time::timeout(Duration::from_secs(5), self.child.wait()).await.is_err() {
            let _ = self.child.kill().await;
        }
    }
}

/// One picture of a page, as Chromium sends it while it draws.
pub struct Frame {
    pub jpeg: Vec<u8>,
    /// What Chromium needs back before it sends the next one.
    pub ack: i64,
}

impl Frame {
    /// The picture in a `Page.screencastFrame`, if that is what `event` is.
    pub fn of(event: &Event) -> Option<Result<Self>> {
        (event.method == "Page.screencastFrame").then(|| {
            let data = event.params["data"].as_str().context("a picture without data")?;
            let jpeg = base64::engine::general_purpose::STANDARD.decode(data)?;
            Ok(Self { jpeg, ack: event.params["sessionId"].as_i64().unwrap_or_default() })
        })
    }
}

#[cfg(test)]
mod tests;
