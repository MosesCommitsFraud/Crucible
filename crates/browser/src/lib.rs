//! A Chromium without a window, driven over the DevTools protocol (CDP). The window shows its pictures and sends back
//! the mouse and the keys, so there is one way for this computer, a server and the agents alike.
//!
//! Spike S4 measured with it how soon a press shows in a picture: fast enough that the window streams the pictures
//! instead of embedding an engine of its own.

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
type Routes = Arc<std::sync::Mutex<HashMap<String, mpsc::UnboundedSender<Event>>>>;

/// How long Chromium may take to start and to answer.
const PATIENCE: Duration = Duration::from_secs(20);

pub mod fetch;

/// A Chromium that is installed here: the one named in `CRUCIBLE_CHROMIUM`, else one in its usual place or on the
/// path. Crucible downloads one only when the user asks, see [`fetch`].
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
#[derive(Clone, Debug)]
pub struct Event {
    pub method: String,
    pub params: Value,
    /// The page it is about.
    pub session: Option<String>,
}

/// A running Chromium with a profile of its own, which goes with it.
pub struct Browser {
    child: Mutex<Child>,
    socket: Arc<Mutex<Socket>>,
    waiting: Waiting,
    events: mpsc::Receiver<Event>,
    /// Where the events of a page go that someone listens to.
    routes: Routes,
    /// Who hears what Chromium tells about itself and all its pages.
    root: Arc<std::sync::Mutex<Vec<mpsc::UnboundedSender<Event>>>>,
    gone: Arc<std::sync::atomic::AtomicBool>,
    next: AtomicU64,
    _profile: Option<tempfile::TempDir>,
}

fn routes(routes: &Routes) -> std::sync::MutexGuard<'_, HashMap<String, mpsc::UnboundedSender<Event>>> {
    routes.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl Browser {
    /// Starts `program` without a window, with an empty profile, drawing `scale` pixels to a point as the screen of
    /// the window does. Only then are its pictures sharp: the emulated scale of a page does not reach them.
    pub async fn launch(program: &Path, scale: f64) -> Result<Self> {
        Self::launch_in(program, scale, None).await
    }

    /// Like [`Browser::launch`], with the profile in `folder`, where it stays for the next time. `None` for one
    /// that goes with the browser.
    pub async fn launch_in(program: &Path, scale: f64, folder: Option<&Path>) -> Result<Self> {
        let temporary = match folder {
            Some(_) => None,
            None => Some(tempfile::tempdir()?),
        };
        let profile = match (folder, &temporary) {
            (Some(folder), _) => folder.to_owned(),
            (None, Some(temporary)) => temporary.path().to_owned(),
            (None, None) => unreachable!(),
        };
        std::fs::create_dir_all(&profile)?;
        // The port of the last time would be read before the new one is written.
        let written = profile.join("DevToolsActivePort");
        let _ = std::fs::remove_file(&written);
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
            .arg(format!("--user-data-dir={}", profile.display()))
            .arg(format!("--force-device-scale-factor={scale}"))
            .arg("about:blank")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .with_context(|| format!("could not start {}", program.display()))?;
        // Chromium writes the port it took and the path of the browser into this file once it listens.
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
        // Bounded: what nobody asks for with `event` is dropped instead of kept.
        let (tell, events) = mpsc::channel(1024);
        let answered = waiting.clone();
        let routed = Routes::default();
        let routed_ = routed.clone();
        let root: Arc<std::sync::Mutex<Vec<mpsc::UnboundedSender<Event>>>> = Arc::default();
        let root_ = root.clone();
        let gone = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let gone_ = gone.clone();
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
                    let route = event.session.as_ref().and_then(|it| routes(&routed_).get(it).cloned());
                    match route {
                        Some(route) => {
                            let _ = route.send(event);
                        }
                        None => {
                            if event.session.is_none() {
                                let mut root =
                                    root_.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                                root.retain(|it| it.send(event.clone()).is_ok());
                            }
                            let _ = tell.try_send(event);
                        }
                    }
                }
            }
            // Those who listen hear the end.
            gone_.store(true, Ordering::Relaxed);
            routes(&routed_).clear();
            root_.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clear();
            answered.lock().await.clear();
        });
        Ok(Self {
            child: Mutex::new(child),
            socket: Arc::new(Mutex::new(socket)),
            waiting,
            events,
            routes: routed,
            root,
            gone,
            next: AtomicU64::new(1),
            _profile: temporary,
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

    /// Whether Chromium has ended, or the connection to it.
    pub fn is_gone(&self) -> bool {
        self.gone.load(Ordering::Relaxed)
    }

    /// What Chromium tells about the page of `session` from now on, which [`Browser::event`] then no longer
    /// gets. Ends once Chromium is gone.
    pub fn listen(&self, session: &str) -> mpsc::UnboundedReceiver<Event> {
        let (tell, heard) = mpsc::unbounded_channel();
        if !self.is_gone() {
            routes(&self.routes).insert(session.to_owned(), tell);
        }
        heard
    }

    /// What Chromium tells about itself, such as `Target.targetInfoChanged`, from now on. Ends once it is gone.
    pub fn listen_to_all(&self) -> mpsc::UnboundedReceiver<Event> {
        let (tell, heard) = mpsc::unbounded_channel();
        if !self.is_gone() {
            self.root.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(tell);
        }
        heard
    }

    pub fn forget(&self, session: &str) {
        routes(&self.routes).remove(session);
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

    /// A PNG of what the page of `session` shows now.
    pub async fn picture(&self, session: &str) -> Result<Vec<u8>> {
        let taken = self.call(Some(session), "Page.captureScreenshot", json!({ "format": "png" })).await?;
        let data = taken["data"].as_str().context("a picture without data")?;
        Ok(base64::engine::general_purpose::STANDARD.decode(data)?)
    }

    /// Ends Chromium and waits for it.
    pub async fn close(&self) {
        let _ = self.call(None, "Browser.close", json!({})).await;
        let mut child = self.child.lock().await;
        if tokio::time::timeout(Duration::from_secs(5), child.wait()).await.is_err() {
            let _ = child.kill().await;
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
