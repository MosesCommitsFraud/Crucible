//! A browser per project, without a window: Chromium, driven over the DevTools protocol. The window watches one of
//! its tabs as pictures and sends back what the user does there, so `localhost` always means this computer.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant, SystemTime};

use crucible_browser::{Browser, Event, Frame, fetch};
use crucible_proto::{
    BrowserAct, BrowserInput, BrowserPage, BrowserSaid, BrowserSeen, BrowserTab, Channel, Cookies, Failure,
    FailureKind, PointerButton, ProfileId, ProjectId, Reply, ThreadId,
};
use serde_json::{Value, json};
use tokio::sync::{Mutex, mpsc};

use crate::connection::Out;

mod agents;
pub use agents::{ALL as TOOLS, tools as agent_tools};

/// Pictures are drawn at this many pixels a point and made smaller for a window that needs fewer. Chromium only
/// draws sharp at the scale it was started with.
const DRAWN: f64 = 2.0;
/// A browser that nobody watched or used this long stops. It starts again, with its logins, when it is needed.
const IDLE: Duration = Duration::from_secs(15 * 60);
const DAY: Duration = Duration::from_secs(24 * 60 * 60);
/// So often is looked for both.
const TIDY: Duration = Duration::from_secs(60);

/// Whose browser it is: the project's, with the user's logins there, or one thread's own, which starts empty and is
/// gone once it stops.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    Project(Option<ProjectId>),
    Own(ThreadId),
    /// The same for all projects.
    Named(ProfileId),
    Incognito,
}

impl Place {
    /// Whose browser `thread` of `project` uses: its own if another agent gave it its task, unless the user shares
    /// the logins.
    pub fn of(project: Option<ProjectId>, thread: ThreadId, given: bool, shared: bool) -> Self {
        if given && !shared { Self::Own(thread) } else { Self::Project(project) }
    }

    /// The same with another profile. A browser of a thread's own has none to change.
    pub fn with(self, profile: Cookies) -> Self {
        match (self, profile) {
            (Self::Project(_), Cookies::Named(id)) => Self::Named(id),
            (Self::Project(_), Cookies::Incognito) => Self::Incognito,
            _ => self,
        }
    }

    fn has(self, profile: Cookies) -> bool {
        match profile {
            Cookies::Usual => matches!(self, Self::Project(_)),
            Cookies::Incognito => self == Self::Incognito,
            Cookies::Named(id) => self == Self::Named(id),
        }
    }
}

/// The browsers that run, by project or thread. Each keeps its profile in `folder`, so logins stay.
#[derive(Clone)]
pub struct Browsers {
    folder: PathBuf,
    running: Arc<Mutex<HashMap<Place, Arc<Browser>>>>,
    /// The tab the agents of a project used last.
    used: Arc<Mutex<HashMap<Place, String>>>,
    /// Where pictures for agents go.
    shots: PathBuf,
    /// For how many days. Zero is forever.
    shots_kept: Arc<AtomicU32>,
    /// The browsers the user controls now, which agents wait for.
    held: Arc<std::sync::Mutex<std::collections::HashSet<Place>>>,
    /// When each browser was last used, and how many tabs of it a window watches now.
    used_at: UsedAt,
    installing: Arc<Mutex<()>>,
}

/// When each browser was last used, and how many of its tabs windows watch.
type UsedAt = Arc<std::sync::Mutex<HashMap<Place, (Instant, usize)>>>;

/// A tab of `project` that a window watches, until it is dropped.
struct Watching {
    used_at: UsedAt,
    place: Place,
}

impl Drop for Watching {
    fn drop(&mut self) {
        let mut used = self.used_at.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let it = used.entry(self.place).or_insert((Instant::now(), 0));
        *it = (Instant::now(), it.1.saturating_sub(1));
    }
}

/// Where the profiles the user made are, beside those of the projects.
const PROFILES: &str = "profiles";
/// Where a Chromium that Crucible downloaded is.
const PROGRAM: &str = "program";

/// Deletes a folder, also if a program that just ended still holds a file in it for a moment.
async fn empty(folder: &std::path::Path) -> std::io::Result<()> {
    let mut left = 30;
    loop {
        match std::fs::remove_dir_all(folder) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(_) if left > 0 => left -= 1,
            done => return done,
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

fn failed(error: impl std::fmt::Display) -> Failure {
    Failure::new(FailureKind::Internal, format!("{error:#}"))
}

impl Browsers {
    pub fn new(folder: PathBuf, shots: PathBuf) -> Self {
        Self {
            folder,
            running: Arc::default(),
            used: Arc::default(),
            shots,
            shots_kept: Arc::new(AtomicU32::new(1)),
            held: Arc::default(),
            used_at: Arc::default(),
            installing: Arc::default(),
        }
    }

    fn used_at(&self) -> std::sync::MutexGuard<'_, HashMap<Place, (Instant, usize)>> {
        self.used_at.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Stops browsers nobody uses and deletes old pictures, from now on.
    pub fn keep_tidy(&self) {
        let browsers = self.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(TIDY).await;
                browsers.tidy(Instant::now(), SystemTime::now()).await;
            }
        });
    }

    /// After so many days pictures for agents go. Without a number they stay.
    pub fn keep_shots(&self, days: Option<u32>) {
        self.shots_kept.store(days.unwrap_or_default(), Ordering::Relaxed);
    }

    async fn tidy(&self, now: Instant, today: SystemTime) {
        let idle: Vec<_> = self
            .used_at()
            .iter()
            .filter(|(_, (at, watched))| *watched == 0 && now.saturating_duration_since(*at) >= IDLE)
            .map(|(place, _)| *place)
            .collect();
        for place in idle {
            let stopped = self.running.lock().await.remove(&place);
            self.used_at().remove(&place);
            self.used.lock().await.remove(&place);
            if let Some(browser) = stopped {
                browser.close().await;
            }
        }
        let days = self.shots_kept.load(Ordering::Relaxed);
        let kept = DAY * days;
        let Some(Ok(shots)) = (days > 0).then(|| std::fs::read_dir(&self.shots)) else { return };
        for shot in shots.flatten() {
            let made = shot.metadata().and_then(|it| it.modified());
            if made.is_ok_and(|made| today.duration_since(made).is_ok_and(|age| age >= kept)) {
                let _ = std::fs::remove_file(shot.path());
            }
        }
    }

    /// The browser of `project`, started if it does not run.
    async fn of(&self, place: Place) -> Result<Arc<Browser>, Failure> {
        let mut running = self.running.lock().await;
        self.used_at().entry(place).or_insert((Instant::now(), 0)).0 = Instant::now();
        if let Some(browser) = running.get(&place).filter(|it| !it.is_gone()) {
            return Ok(browser.clone());
        }
        let program =
            crucible_browser::find().or_else(|| fetch::installed(&self.program())).ok_or_else(|| {
                Failure::new(
                    FailureKind::NotFound,
                    "no Chromium, Chrome or Edge is installed on this computer",
                )
            })?;
        // The others get a folder that goes with them.
        let folder = match place {
            Place::Project(project) => {
                Some(self.folder.join(project.map_or_else(|| "none".to_owned(), |it| it.to_string())))
            }
            Place::Named(id) => Some(self.folder.join(PROFILES).join(id.to_string())),
            Place::Own(_) | Place::Incognito => None,
        };
        let browser = Browser::launch_in(&program, DRAWN, folder.as_deref()).await.map_err(failed)?;
        let browser = Arc::new(browser);
        // So that a new title or address is told, also when only a script changed it.
        browser.call(None, "Target.setDiscoverTargets", json!({ "discover": true })).await.map_err(failed)?;
        running.insert(place, browser.clone());
        Ok(browser)
    }

    /// Where a downloaded Chromium goes.
    fn program(&self) -> PathBuf {
        self.folder.join(PROGRAM)
    }

    /// Ends the browsers with `profile` and deletes everything they kept.
    pub async fn clear(&self, profile: Cookies) -> Result<(), Failure> {
        // Held to the end, so that none of them starts again before.
        let mut running = self.running.lock().await;
        let places: Vec<_> = running.keys().filter(|it| it.has(profile)).copied().collect();
        for place in places {
            if let Some(browser) = running.remove(&place) {
                browser.close().await;
            }
            self.used.lock().await.remove(&place);
            self.held.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(&place);
        }
        let folders: Vec<_> = match profile {
            Cookies::Incognito => Vec::new(),
            Cookies::Named(id) => vec![self.folder.join(PROFILES).join(id.to_string())],
            Cookies::Usual => std::fs::read_dir(&self.folder)
                .into_iter()
                .flatten()
                .flatten()
                .filter(|it| it.file_name() != PROFILES && it.file_name() != PROGRAM)
                .map(|it| it.path())
                .collect(),
        };
        for folder in folders {
            empty(&folder).await.map_err(failed)?;
        }
        Ok(())
    }

    pub async fn act(&self, place: Place, act: BrowserAct) -> Result<Reply, Failure> {
        if act == BrowserAct::Install {
            // One at a time: a second asks after the first is done, and finds it there.
            let _installing = self.installing.lock().await;
            fetch::fetch(&self.program()).await.map_err(failed)?;
        }
        let browser = self.of(place).await?;
        let mut opened = None;
        match act {
            BrowserAct::List | BrowserAct::Install => {}
            BrowserAct::Open { url } => {
                let made = browser
                    .call(None, "Target.createTarget", json!({ "url": address(&url) }))
                    .await
                    .map_err(failed)?;
                opened = made["targetId"].as_str().map(str::to_owned);
            }
            BrowserAct::Hold { held } => {
                let mut holding = self.held.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                if held {
                    holding.insert(place);
                } else {
                    holding.remove(&place);
                }
            }
            BrowserAct::Close { tab } => {
                browser.call(None, "Target.closeTarget", json!({ "targetId": tab })).await.map_err(failed)?;
            }
        }
        let mut tabs = tabs(&browser).await?;
        if tabs.is_empty() {
            // A browser without a page is of no use to anyone.
            browser
                .call(None, "Target.createTarget", json!({ "url": "about:blank" }))
                .await
                .map_err(failed)?;
            tabs = self::tabs(&browser).await?;
        }
        Ok(Reply::Browser { tabs, opened })
    }

    /// Shows the tab through `channel` until `taken` ends or the tab does. Returns once it is shown.
    pub async fn watch(
        &self,
        place: Place,
        watched: Watched,
        taken: mpsc::UnboundedReceiver<Vec<u8>>,
        outgoing: mpsc::WeakSender<Out>,
    ) -> Result<(), Failure> {
        let browser = self.of(place).await?;
        let attached = json!({ "targetId": watched.tab, "flatten": true });
        let attached = browser
            .call(None, "Target.attachToTarget", attached)
            .await
            .map_err(|it| Failure::new(FailureKind::NotFound, format!("the tab is gone: {it:#}")))?;
        let session =
            attached["sessionId"].as_str().ok_or_else(|| failed("no session for the tab"))?.to_owned();
        let events = browser.listen(&session);
        let all = browser.listen_to_all();
        self.used_at().entry(place).or_insert((Instant::now(), 0)).1 += 1;
        let watching = Watching { used_at: self.used_at.clone(), place };
        let page = Page {
            browser,
            session,
            tab: watched.tab,
            size: (watched.width, watched.height, watched.scale),
            mobile: false,
            lost: None,
            _watching: watching,
        };
        page.call("Page.enable", json!({})).await?;
        // A title a script sets is not always told by Chromium, so the page tells it.
        page.call("Runtime.enable", json!({})).await?;
        // Also what the page said before: Chromium keeps it until it is asked.
        page.call("Log.enable", json!({})).await?;
        page.call("Runtime.addBinding", json!({ "name": TITLE_TOLD })).await?;
        page.call("Page.addScriptToEvaluateOnNewDocument", json!({ "source": TELL_TITLE })).await?;
        page.call("Runtime.evaluate", json!({ "expression": TELL_TITLE })).await?;
        page.size().await?;
        tokio::spawn(page.show(watched.channel, (events, all), taken, outgoing));
        Ok(())
    }
}

fn text_of(value: &Value) -> Option<String> {
    value.as_str().filter(|it| !it.is_empty()).map(str::to_owned)
}

/// A warning or an error, in the words of the console and of Chromium's log.
fn is_bad(level: &str) -> bool {
    matches!(level, "warning" | "warn" | "error" | "assert")
}

/// The level and text of a line of the console, or of Chromium's log, that `event` tells.
fn said(event: &Event) -> Option<(String, String)> {
    let params = &event.params;
    match event.method.as_str() {
        "Runtime.consoleAPICalled" => {
            let parts: Vec<_> = params["args"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|it| match &it["value"] {
                    Value::String(text) => text.clone(),
                    Value::Null => text_of(&it["description"])
                        .unwrap_or_else(|| text_of(&it["type"]).unwrap_or_default()),
                    other => other.to_string(),
                })
                .collect();
            Some((text_of(&params["type"]).unwrap_or_default(), parts.join(" ")))
        }
        "Runtime.exceptionThrown" => {
            let thrown = &params["exceptionDetails"];
            let text = text_of(&thrown["exception"]["description"]).or_else(|| text_of(&thrown["text"]));
            Some(("error".to_owned(), text.unwrap_or_default()))
        }
        "Log.entryAdded" => {
            let entry = &params["entry"];
            let mut text = text_of(&entry["text"]).unwrap_or_default();
            if let Some(url) = text_of(&entry["url"]) {
                text = format!("{text} ({url})");
            }
            Some((text_of(&entry["level"]).unwrap_or_default(), text))
        }
        _ => None,
    }
}

/// What a page calls when its title changes.
const TITLE_TOLD: &str = "crucibleTitleTold";
/// Calls it for every change of the title.
const TELL_TITLE: &str = "(() => {
    if (window.crucibleTellsTitle) return;
    window.crucibleTellsTitle = true;
    let told = document.title;
    const tell = () => {
        if (document.title !== told && window.crucibleTitleTold) {
            told = document.title;
            window.crucibleTitleTold(told);
        }
    };
    new MutationObserver(tell).observe(document, { subtree: true, childList: true, characterData: true });
})()";

/// The name of the error on Chromium's own page about it.
const ERROR_CODE: &str = "document.querySelector('.error-code')?.textContent ?? ''";

/// What the window watches.
pub struct Watched {
    pub tab: String,
    pub channel: u32,
    pub width: u32,
    pub height: u32,
    pub scale: f32,
}

async fn tabs(browser: &Browser) -> Result<Vec<BrowserTab>, Failure> {
    let found = browser.call(None, "Target.getTargets", json!({})).await.map_err(failed)?;
    let all = found["targetInfos"].as_array().cloned().unwrap_or_default();
    Ok(all
        .iter()
        .filter(|it| it["type"] == "page")
        .map(|it| BrowserTab { id: text(&it["targetId"]), url: text(&it["url"]), title: text(&it["title"]) })
        .collect())
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

/// What the user wrote into the address bar, as an address: without a scheme, local ones are plain HTTP.
pub fn address(written: &str) -> String {
    let written = written.trim();
    if written.contains("://") || written.starts_with("about:") || written.starts_with("data:") {
        return written.to_owned();
    }
    let host = written.split(['/', '?', '#']).next().unwrap_or_default();
    let name = host.rsplit_once(':').map_or(host, |(name, _)| name);
    let local =
        matches!(name, "localhost" | "127.0.0.1" | "[::1]" | "0.0.0.0") || name.ends_with(".localhost");
    format!("{}://{written}", if local { "http" } else { "https" })
}

struct Page {
    browser: Arc<Browser>,
    session: String,
    tab: String,
    /// Points wide and high, and pixels a point of the window.
    size: (u32, u32, f32),
    mobile: bool,
    /// The address that did not come, while Chromium shows its own page about that.
    lost: Option<String>,
    _watching: Watching,
}

impl Page {
    async fn call(&self, method: &str, params: Value) -> Result<Value, Failure> {
        self.browser.call(Some(&self.session), method, params).await.map_err(failed)
    }

    async fn size(&self) -> Result<(), Failure> {
        let (width, height, scale) = self.size;
        let (width, height) = (width.clamp(1, 8000), height.clamp(1, 8000));
        let mobile = self.mobile;
        let metrics =
            json!({ "width": width, "height": height, "deviceScaleFactor": DRAWN, "mobile": mobile });
        self.call("Emulation.setDeviceMetricsOverride", metrics).await?;
        self.call("Emulation.setTouchEmulationEnabled", json!({ "enabled": mobile, "maxTouchPoints": 5 }))
            .await?;
        let touch = json!({ "enabled": mobile, "configuration": "mobile" });
        self.call("Emulation.setEmitTouchEventsForMouse", touch).await?;
        let _ = self.call("Page.stopScreencast", json!({})).await;
        // Without a size, Chromium makes the pictures one pixel a point.
        let scale = f64::from(scale).clamp(0.5, DRAWN);
        let (wide, high) = (f64::from(width) * scale, f64::from(height) * scale);
        let format = json!({ "format": "jpeg", "quality": 80, "everyNthFrame": 1, "maxWidth": wide, "maxHeight": high });
        self.call("Page.startScreencast", format).await?;
        Ok(())
    }

    async fn page(&self, loading: bool) -> Result<BrowserPage, Failure> {
        let info = self.browser.call(None, "Target.getTargetInfo", json!({ "targetId": self.tab })).await;
        let info = info.map_err(failed)?;
        let history = self.call("Page.getNavigationHistory", json!({})).await?;
        let at = history["currentIndex"].as_u64().unwrap_or_default();
        let count = history["entries"].as_array().map_or(0, Vec::len) as u64;
        // Chromium's own title of the tab can lag behind the page's.
        let title = self
            .call("Runtime.evaluate", json!({ "expression": "document.title", "returnByValue": true }))
            .await;
        let title = title.ok().map(|it| text(&it["result"]["value"])).filter(|it| !it.is_empty());
        let failed = match &self.lost {
            Some(_) => {
                let code = json!({ "expression": ERROR_CODE, "returnByValue": true });
                let code = self.call("Runtime.evaluate", code).await;
                Some(code.map(|it| text(&it["result"]["value"])).unwrap_or_default())
            }
            None => None,
        };
        Ok(BrowserPage {
            failed,
            url: self.lost.clone().unwrap_or_else(|| text(&info["targetInfo"]["url"])),
            title: title.unwrap_or_else(|| text(&info["targetInfo"]["title"])),
            loading,
            back: at > 0,
            forward: at + 1 < count,
        })
    }

    async fn go(&self, by: i64) -> Result<(), Failure> {
        let history = self.call("Page.getNavigationHistory", json!({})).await?;
        let at = history["currentIndex"].as_i64().unwrap_or_default() + by;
        if let Some(entry) = history["entries"].as_array().and_then(|it| it.get(usize::try_from(at).ok()?)) {
            self.call("Page.navigateToHistoryEntry", json!({ "entryId": entry["id"] })).await?;
        }
        Ok(())
    }

    async fn take(&mut self, input: BrowserInput) -> Result<(), Failure> {
        let mouse = |kind: &str, x: f32, y: f32, button: PointerButton, clicks: u8| json!({ "type": kind, "x": x, "y": y, "button": button_name(button), "clickCount": clicks });
        match input {
            BrowserInput::Move { x, y } => {
                self.call("Input.dispatchMouseEvent", mouse("mouseMoved", x, y, PointerButton::None, 0))
                    .await?;
            }
            BrowserInput::Press { x, y, button, clicks } => {
                self.call("Input.dispatchMouseEvent", mouse("mousePressed", x, y, button, clicks)).await?;
            }
            BrowserInput::Release { x, y, button, clicks } => {
                self.call("Input.dispatchMouseEvent", mouse("mouseReleased", x, y, button, clicks)).await?;
            }
            BrowserInput::Wheel { x, y, dx, dy } => {
                let wheel = json!({ "type": "mouseWheel", "x": x, "y": y, "deltaX": dx, "deltaY": dy });
                self.call("Input.dispatchMouseEvent", wheel).await?;
            }
            BrowserInput::Write { text } => {
                self.call("Input.insertText", json!({ "text": text })).await?;
            }
            BrowserInput::Key { key, code, number, modifiers } => {
                // Enter and Tab also write, unless a modifier makes them a shortcut.
                let written = match key.as_str() {
                    "Enter" if modifiers == 0 => Some("\r"),
                    "Tab" if modifiers & 7 == 0 => Some("\t"),
                    _ => None,
                };
                let mut down = json!({
                    "type": if written.is_some() { "keyDown" } else { "rawKeyDown" },
                    "key": key, "code": code, "windowsVirtualKeyCode": number, "modifiers": modifiers,
                });
                if let Some(written) = written {
                    down["text"] = written.into();
                }
                self.call("Input.dispatchKeyEvent", down).await?;
                let up = json!({ "type": "keyUp", "key": key, "code": code, "windowsVirtualKeyCode": number, "modifiers": modifiers });
                self.call("Input.dispatchKeyEvent", up).await?;
            }
            BrowserInput::Size { width, height, scale, mobile } => {
                self.size = (width, height, scale);
                self.mobile = mobile;
                self.size().await?;
            }
            BrowserInput::Scheme { dark } => {
                let value = dark.map_or("", |dark| if dark { "dark" } else { "light" });
                let media = json!({ "features": [{ "name": "prefers-color-scheme", "value": value }] });
                self.call("Emulation.setEmulatedMedia", media).await?;
            }
            BrowserInput::Go { url } => {
                self.call("Page.navigate", json!({ "url": address(&url) })).await?;
            }
            BrowserInput::Back => self.go(-1).await?,
            BrowserInput::Forward => self.go(1).await?,
            BrowserInput::Reload => {
                self.call("Page.reload", json!({})).await?;
            }
            BrowserInput::ReloadAll => {
                self.call("Page.reload", json!({ "ignoreCache": true })).await?;
            }
            BrowserInput::Stop => {
                self.call("Page.stopLoading", json!({})).await?;
            }
            BrowserInput::Forget { cookies } => {
                let what = if cookies { "Network.clearBrowserCookies" } else { "Network.clearBrowserCache" };
                self.call(what, json!({})).await?;
            }
        }
        Ok(())
    }

    /// Passes pictures and changes of the page on until either side ends. Then an empty frame tells the window.
    async fn show(
        mut self,
        channel: u32,
        (mut events, mut all): (mpsc::UnboundedReceiver<Event>, mpsc::UnboundedReceiver<Event>),
        mut taken: mpsc::UnboundedReceiver<Vec<u8>>,
        outgoing: mpsc::WeakSender<Out>,
    ) {
        let channel = Channel(channel);
        let send = async |seen: Option<BrowserSeen>| {
            let Some(outgoing) = outgoing.upgrade() else { return false };
            let payload = seen.map(|it| it.encode()).unwrap_or_default();
            outgoing.send(Out::Frame(crucible_proto::Frame { channel, payload })).await.is_ok()
        };
        let mut loading = false;
        if let Ok(all) = self.call("Page.getFrameTree", json!({})).await {
            self.lost = text_of(&all["frameTree"]["frame"]["unreachableUrl"]);
        }
        if let Ok(page) = self.page(loading).await
            && !send(Some(BrowserSeen::Page(page))).await
        {
            return self.end().await;
        }
        loop {
            tokio::select! {
                event = events.recv() => {
                    let Some(event) = event else { break };
                    if let Some(frame) = Frame::of(&event) {
                        let Ok(frame) = frame else { continue };
                        let _ = self.call("Page.screencastFrameAck", json!({ "sessionId": frame.ack })).await;
                        if !send(Some(BrowserSeen::Picture(frame.jpeg))).await {
                            return self.end().await;
                        }
                        continue;
                    }
                    if let Some((level, text)) = said(&event) {
                        if is_bad(&level) && !send(Some(BrowserSeen::Said(BrowserSaid { level, text }))).await {
                            return self.end().await;
                        }
                        continue;
                    }
                    let main = event.params["frame"]["parentId"].is_null();
                    if event.method == "Page.frameNavigated" && main && !send(Some(BrowserSeen::Loaded)).await {
                        return self.end().await;
                    }
                    if event.method == "Page.frameNavigated" && main {
                        self.lost = text_of(&event.params["frame"]["unreachableUrl"]);
                    }
                    let changed = match event.method.as_str() {
                        "Page.frameStartedLoading" => {
                            loading = true;
                            true
                        }
                        "Page.frameStoppedLoading" | "Page.loadEventFired" => {
                            loading = false;
                            true
                        }
                        "Page.frameNavigated" => main,
                        "Page.navigatedWithinDocument" | "Page.domContentEventFired" => true,
                        "Runtime.bindingCalled" => event.params["name"] == TITLE_TOLD,
                        "Inspector.detached" | "Target.detachedFromTarget" => break,
                        _ => false,
                    };
                    if changed && let Ok(page) = self.page(loading).await && !send(Some(BrowserSeen::Page(page))).await {
                        return self.end().await;
                    }
                }
                event = all.recv() => {
                    let Some(event) = event else { break };
                    let page = event.params["targetInfo"]["type"] == "page" || event.method == "Target.targetDestroyed";
                    let changed = matches!(
                        event.method.as_str(),
                        "Target.targetCreated" | "Target.targetDestroyed" | "Target.targetInfoChanged"
                    );
                    if page && changed && let Ok(all) = tabs(&self.browser).await && !send(Some(BrowserSeen::Tabs(all))).await {
                        return self.end().await;
                    }
                    let about = &event.params["targetInfo"]["targetId"];
                    let tab = if about.is_null() { &event.params["targetId"] } else { about };
                    if tab.as_str() != Some(self.tab.as_str()) {
                        continue;
                    }
                    match event.method.as_str() {
                        "Target.targetDestroyed" => break,
                        "Target.targetInfoChanged" => {
                            if let Ok(page) = self.page(loading).await && !send(Some(BrowserSeen::Page(page))).await {
                                return self.end().await;
                            }
                        }
                        _ => {}
                    }
                }
                bytes = taken.recv() => match bytes.as_deref().map(BrowserInput::decode) {
                    Some(Some(input)) => {
                        if let Err(failure) = self.take(input).await {
                            log::debug!("the browser did not take what was done: {}", failure.message);
                        }
                    }
                    Some(None) => {}
                    None => return self.end().await,
                },
            }
        }
        send(None).await;
        self.end().await;
    }

    async fn end(self) {
        self.browser.forget(&self.session);
        let _ =
            self.browser.call(None, "Target.detachFromTarget", json!({ "sessionId": self.session })).await;
    }
}

fn button_name(button: PointerButton) -> &'static str {
    match button {
        PointerButton::None => "none",
        PointerButton::Left => "left",
        PointerButton::Middle => "middle",
        PointerButton::Right => "right",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Needs a Chromium: `cargo test -p crucibled browser -- --ignored`.
    #[tokio::test]
    #[ignore = "starts a Chromium"]
    async fn a_tab_is_shown_and_goes_where_it_is_told() {
        let folder = tempfile::tempdir().unwrap();
        let browsers = Browsers::new(folder.path().join("browser"), folder.path().join("shots"));
        let page = "data:text/html,<title>First</title><body style='background:red'>";
        let Reply::Browser { tabs, opened } =
            browsers.act(Place::Project(None), BrowserAct::Open { url: page.into() }).await.unwrap()
        else {
            panic!("no tabs")
        };
        let tab = tabs.iter().find(|it| it.url.starts_with("data:")).unwrap().id.clone();
        assert_eq!(opened.as_ref(), Some(&tab));
        let (outgoing, mut sent) = mpsc::channel(64);
        let (input, taken) = mpsc::unbounded_channel();
        let watched = Watched { tab: tab.clone(), channel: 9, width: 400, height: 300, scale: 1.0 };
        browsers.watch(Place::Project(None), watched, taken, outgoing.downgrade()).await.unwrap();
        let mut seen = async |wanted: &dyn Fn(&BrowserSeen) -> bool| loop {
            let Some(Out::Frame(frame)) =
                tokio::time::timeout(Duration::from_secs(20), sent.recv()).await.unwrap()
            else {
                continue;
            };
            assert_eq!(frame.channel, Channel(9));
            let seen = BrowserSeen::decode(&frame.payload).expect("the tab ended");
            if wanted(&seen) {
                return seen;
            }
        };
        let BrowserSeen::Picture(jpeg) = seen(&|it| matches!(it, BrowserSeen::Picture(_))).await else {
            panic!()
        };
        let picture = image::load_from_memory(&jpeg).unwrap();
        assert_eq!((picture.width(), picture.height()), (400, 300));
        let next = "data:text/html,<title>Second</title>";
        input.send(BrowserInput::Go { url: next.into() }.encode()).unwrap();
        let wanted = |it: &BrowserSeen| matches!(it, BrowserSeen::Page(page) if page.title == "Second");
        let BrowserSeen::Page(page) = seen(&wanted).await else { panic!() };
        assert!(page.back && !page.forward);
        input.send(BrowserInput::Back.encode()).unwrap();
        let wanted = |it: &BrowserSeen| matches!(it, BrowserSeen::Page(page) if page.title == "First");
        let BrowserSeen::Page(page) = seen(&wanted).await else { panic!() };
        assert!(!page.back && page.forward);
        // A press reaches the page where it was made.
        let pressing = "data:text/html,<title>Ready</title><body style='margin:0;height:100vh' \
                        onmousedown=\"document.title='Pressed'\">";
        input.send(BrowserInput::Go { url: pressing.into() }.encode()).unwrap();
        seen(&|it: &BrowserSeen| matches!(it, BrowserSeen::Page(page) if page.title == "Ready")).await;
        let (x, y, button, clicks) = (20.0, 20.0, crucible_proto::PointerButton::Left, 1);
        input.send(BrowserInput::Move { x, y }.encode()).unwrap();
        input.send(BrowserInput::Press { x, y, button, clicks }.encode()).unwrap();
        input.send(BrowserInput::Release { x, y, button, clicks }.encode()).unwrap();
        seen(&|it: &BrowserSeen| matches!(it, BrowserSeen::Page(page) if page.title == "Pressed")).await;
        // A warning and an error reach the window, and a new page ends them.
        let noisy = "data:text/html,<title>Noisy</title><script>console.warn('slow'); \
                     setTimeout(() => { throw new Error('broken') })</script>";
        input.send(BrowserInput::Go { url: noisy.into() }.encode()).unwrap();
        seen(&|it: &BrowserSeen| matches!(it, BrowserSeen::Loaded)).await;
        seen(&|it: &BrowserSeen| matches!(it, BrowserSeen::Said(said) if said.text == "slow")).await;
        seen(&|it: &BrowserSeen| matches!(it, BrowserSeen::Said(said) if said.text.contains("broken"))).await;
        // Nothing listens there: why is told, with the address that was gone to.
        input.send(BrowserInput::Go { url: "http://localhost:1/x".into() }.encode()).unwrap();
        let wanted = |it: &BrowserSeen| matches!(it, BrowserSeen::Page(page) if page.failed.as_ref().is_some_and(|it| !it.is_empty()));
        let BrowserSeen::Page(page) = seen(&wanted).await else { panic!() };
        assert_eq!(
            (page.url.as_str(), page.failed.as_deref()),
            ("http://localhost:1/x", Some("ERR_UNSAFE_PORT"))
        );
        // Another tab, such as one an agent opens, is told to whoever watches.
        let other = "data:text/html,<title>Other</title>";
        browsers.act(Place::Project(None), BrowserAct::Open { url: other.into() }).await.unwrap();
        let wanted = |it: &BrowserSeen| matches!(it, BrowserSeen::Tabs(tabs) if tabs.iter().any(|it| it.title == "Other"));
        seen(&wanted).await;
        let closed = tab.clone();
        let Reply::Browser { tabs, .. } =
            browsers.act(Place::Project(None), BrowserAct::Close { tab }).await.unwrap()
        else {
            panic!()
        };
        assert!(tabs.iter().all(|it| it.id != closed) && tabs.iter().any(|it| it.title == "Other"));
    }

    #[test]
    fn a_thread_another_agent_started_has_a_browser_of_its_own_unless_logins_are_shared() {
        let (project, thread) = (Some(ProjectId::new()), ThreadId::new());
        assert_eq!(Place::of(project, thread, false, false), Place::Project(project));
        assert_eq!(Place::of(project, thread, true, false), Place::Own(thread));
        assert_eq!(Place::of(project, thread, true, true), Place::Project(project));
    }

    #[test]
    fn a_profile_is_the_same_in_all_projects() {
        let (id, place) = (ProfileId::new(), Place::Project(Some(ProjectId::new())));
        assert_eq!(place.with(Cookies::Usual), place);
        assert_eq!(place.with(Cookies::Named(id)), Place::Project(None).with(Cookies::Named(id)));
        assert_eq!(place.with(Cookies::Incognito), Place::Incognito);
        let own = Place::Own(ThreadId::new());
        assert_eq!(own.with(Cookies::Named(id)), own);
    }

    #[tokio::test]
    async fn what_a_profile_kept_can_be_deleted() {
        let folder = tempfile::tempdir().unwrap();
        let browsers = Browsers::new(folder.path().join("browser"), folder.path().join("shots"));
        let (work, home) = (ProfileId::new(), ProfileId::new());
        let of = |name: &str| folder.path().join("browser").join(name);
        let kept = [format!("profiles/{work}"), format!("profiles/{home}"), "none".into(), "program".into()];
        for it in &kept {
            std::fs::create_dir_all(of(it)).unwrap();
            std::fs::write(of(it).join("Cookies"), b"x").unwrap();
        }
        let there = || kept.each_ref().map(|it| of(it).exists());
        browsers.clear(Cookies::Named(work)).await.unwrap();
        assert_eq!(there(), [false, true, true, true]);
        browsers.clear(Cookies::Usual).await.unwrap();
        assert_eq!(there(), [false, true, false, true]);
        // There is nothing left of it, which is fine.
        browsers.clear(Cookies::Named(work)).await.unwrap();
        browsers.clear(Cookies::Incognito).await.unwrap();
    }

    #[tokio::test]
    async fn a_browser_nobody_uses_stops_and_old_pictures_go() {
        let folder = tempfile::tempdir().unwrap();
        let shots = folder.path().join("shots");
        std::fs::create_dir_all(&shots).unwrap();
        std::fs::write(shots.join("tab-1.png"), b"png").unwrap();
        let browsers = Browsers::new(folder.path().join("browser"), shots.clone());
        let (watched, idle) = (Place::Project(Some(ProjectId::new())), Place::Own(ThreadId::new()));
        let start = Instant::now();
        browsers.used_at().insert(watched, (start, 1));
        browsers.used_at().insert(idle, (start, 0));
        // Not yet: neither was left long enough, and the picture is new.
        browsers.tidy(start + IDLE / 2, SystemTime::now()).await;
        assert_eq!(browsers.used_at().len(), 2);
        assert!(shots.join("tab-1.png").exists());
        browsers.tidy(start + IDLE, SystemTime::now() + DAY).await;
        // What a window watches stays, however long.
        assert_eq!(browsers.used_at().keys().copied().collect::<Vec<_>>(), vec![watched]);
        assert!(!shots.join("tab-1.png").exists());
        // Once the window lets go of it, it is idle from then on.
        drop(Watching { used_at: browsers.used_at.clone(), place: watched });
        assert_eq!(browsers.used_at()[&watched].1, 0);
    }

    #[test]
    fn a_written_address_gets_a_scheme() {
        assert_eq!(address("localhost:3000"), "http://localhost:3000");
        assert_eq!(address(" 127.0.0.1:8080/api?x=1 "), "http://127.0.0.1:8080/api?x=1");
        assert_eq!(address("app.localhost/"), "http://app.localhost/");
        assert_eq!(address("example.com"), "https://example.com");
        assert_eq!(address("http://example.com"), "http://example.com");
        assert_eq!(address("about:blank"), "about:blank");
    }
}
