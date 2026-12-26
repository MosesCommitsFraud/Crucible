//! A browser per project, without a window: Chromium, driven over the DevTools protocol. The window watches one of
//! its tabs as pictures and sends back what the user does there, so `localhost` always means this computer.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant, SystemTime};

use crucible_browser::{Browser, Event, fetch};
use crucible_proto::{
    BrowserAct, BrowserTab, BrowserWish, Cookies, Failure, FailureKind, ProfileId, ProjectId, Reply,
    ThreadId, Videos,
};
use serde_json::{Value, json};
use tokio::sync::{Mutex, Semaphore, broadcast, mpsc};

use crate::connection::Out;

mod acts;
mod agents;
mod asks;
mod drawn;
mod hands;
mod icon;
mod page;
mod record;
mod stays;
mod taken;
mod tools;
pub use drawn::{Drawn, Source};
use page::{Heard, Page, Reach, Told};
use record::Recording;
use stays::Dialogs;
pub use tools::{ALL as TOOLS, tools as agent_tools};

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
    /// For pages that agents wrote. Nobody sees it.
    Pages,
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
    /// What agents do, for whoever watches.
    told: broadcast::Sender<Told>,
    /// The tabs agents used, which Crucible stays attached to.
    stays: Arc<Mutex<HashMap<String, Reach>>>,
    dialogs: Dialogs,
    films: Arc<Mutex<Vec<Recording>>>,
    /// What they show.
    videos: Arc<std::sync::Mutex<Videos>>,
    /// How agents want tabs to look that no window shows yet.
    wishes: Arc<std::sync::Mutex<HashMap<String, BrowserWish>>>,
    /// The tabs that windows show now, each as often as it is.
    seen: Seen,
    /// So many pages are drawn at once.
    drawing: Arc<Semaphore>,
}

type Seen = Arc<std::sync::Mutex<Vec<String>>>;

/// When each browser was last used, and how many of its tabs windows watch.
type UsedAt = Arc<std::sync::Mutex<HashMap<Place, (Instant, usize)>>>;

/// A tab of `project` that a window watches, until it is dropped.
struct Watching {
    browsers: Browsers,
    place: Place,
    tab: String,
}

impl Drop for Watching {
    fn drop(&mut self) {
        let mut used = self.browsers.used_at();
        let it = used.entry(self.place).or_insert((Instant::now(), 0));
        *it = (Instant::now(), it.1.saturating_sub(1));
        let mut seen = self.browsers.seen.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(at) = seen.iter().position(|it| *it == self.tab) {
            seen.swap_remove(at);
        }
    }
}

/// Where the profiles the user made are, beside those of the projects.
const PROFILES: &str = "profiles";
/// Where a Chromium that Crucible downloaded is.
const PROGRAM: &str = "program";
/// Files that pages gave, and files for pages from another computer. They go after a day.
const DOWNLOADS: &str = "downloads";
const GIVEN: &str = "given";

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

/// Deletes what is in `folder` for longer than `kept`.
fn sweep(folder: &std::path::Path, today: SystemTime, kept: Duration) {
    for it in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let made = it.metadata().and_then(|it| it.modified());
        if made.is_ok_and(|made| today.duration_since(made).is_ok_and(|age| age >= kept)) {
            let path = it.path();
            let _ = if path.is_dir() { std::fs::remove_dir_all(path) } else { std::fs::remove_file(path) };
        }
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
            told: broadcast::channel(16).0,
            stays: Arc::default(),
            dialogs: Dialogs::default(),
            films: Arc::default(),
            videos: Arc::default(),
            wishes: Arc::default(),
            seen: Arc::default(),
            drawing: Arc::new(Semaphore::new(2)),
        }
    }

    fn used_at(&self) -> std::sync::MutexGuard<'_, HashMap<Place, (Instant, usize)>> {
        self.used_at.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn is_seen(&self, tab: &str) -> bool {
        self.seen.lock().unwrap_or_else(std::sync::PoisonError::into_inner).iter().any(|it| it == tab)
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

    /// How videos look that begin from now on.
    pub fn film_as(&self, videos: Videos) {
        *self.videos.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = videos;
    }

    async fn tidy(&self, now: Instant, today: SystemTime) {
        // Nothing is asked of one that only records, but the video would be gone.
        let filmed: Vec<_> =
            self.films.lock().await.iter().filter(|it| !it.is_over()).map(|it| it.place).collect();
        let idle: Vec<_> = self
            .used_at()
            .iter()
            .filter(|(_, (at, watched))| *watched == 0 && now.saturating_duration_since(*at) >= IDLE)
            .map(|(place, _)| *place)
            .filter(|it| !filmed.contains(it))
            .collect();
        for place in idle {
            let stopped = self.running.lock().await.remove(&place);
            self.used_at().remove(&place);
            self.used.lock().await.remove(&place);
            if let Some(browser) = stopped {
                browser.close().await;
            }
        }
        self.stays.lock().await.retain(|_, it| !it.browser.is_gone());
        for folder in [DOWNLOADS, GIVEN] {
            sweep(&self.folder.join(folder), today, DAY);
        }
        let days = self.shots_kept.load(Ordering::Relaxed);
        if days > 0 {
            sweep(&self.shots, today, DAY * days);
        }
    }

    /// Whether there is a Chromium to start.
    pub fn is_there(&self) -> bool {
        self.found().is_some()
    }

    fn found(&self) -> Option<PathBuf> {
        crucible_browser::find().or_else(|| fetch::installed(&self.program()))
    }

    /// The browser of `project`, started if it does not run.
    async fn of(&self, place: Place) -> Result<Arc<Browser>, Failure> {
        let mut running = self.running.lock().await;
        self.used_at().entry(place).or_insert((Instant::now(), 0)).0 = Instant::now();
        if let Some(browser) = running.get(&place).filter(|it| !it.is_gone()) {
            return Ok(browser.clone());
        }
        let program = self.found().ok_or_else(|| {
            Failure::new(FailureKind::NotFound, "no Chromium, Chrome or Edge is installed on this computer")
        })?;
        // The others get a folder that goes with them.
        let folder = match place {
            Place::Project(project) => {
                Some(self.folder.join(project.map_or_else(|| "none".to_owned(), |it| it.to_string())))
            }
            Place::Named(id) => Some(self.folder.join(PROFILES).join(id.to_string())),
            Place::Own(_) | Place::Incognito | Place::Pages => None,
        };
        let browser = Browser::launch_in(&program, DRAWN, folder.as_deref()).await.map_err(failed)?;
        let browser = Arc::new(browser);
        // So that a new title or address is told, also when only a script changed it.
        browser.call(None, "Target.setDiscoverTargets", json!({ "discover": true })).await.map_err(failed)?;
        let downloads = self.folder.join(DOWNLOADS);
        std::fs::create_dir_all(&downloads).map_err(failed)?;
        // Under a name of their own, so that no page chooses where a file goes.
        let kept = json!({ "behavior": "allowAndName", "downloadPath": downloads, "eventsEnabled": true });
        browser.call(None, "Browser.setDownloadBehavior", kept).await.map_err(failed)?;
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
                .filter(|it| {
                    ![PROFILES, PROGRAM, DOWNLOADS, GIVEN].iter().any(|kept| it.file_name() == *kept)
                })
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
        let (mut opened, mut closed) = (None, None);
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
                closed = Some(tab);
            }
        }
        let mut tabs = tabs(&browser).await?;
        // Chromium may still name it for a moment.
        tabs.retain(|it| Some(&it.id) != closed.as_ref());
        self.forget_films(place, &tabs).await;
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
        let heard = Heard {
            events: browser.listen(&session),
            all: browser.listen_to_all(),
            told: self.told.subscribe(),
            taken,
        };
        self.used_at().entry(place).or_insert((Instant::now(), 0)).1 += 1;
        let tab = watched.tab.clone();
        // Only a window that knows wishes counts.
        if watched.answers {
            self.seen.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(tab.clone());
        }
        let watching = Watching { browsers: self.clone(), place, tab };
        let wish = if watched.answers {
            self.wishes.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(&watched.tab)
        } else {
            None
        };
        let folders = (self.folder.join(DOWNLOADS), self.folder.join(GIVEN));
        let (page, hands) =
            Page::new(Reach { browser, session }, watched, outgoing, folders, watching, self.dialogs.clone())
                .await?;
        tokio::spawn(page.show(hands, heard, wish));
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

/// What the window watches.
pub struct Watched {
    pub tab: String,
    pub channel: u32,
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    /// The window can answer what the page asks.
    pub answers: bool,
}

/// How the addresses of pages start that are no tabs of the user's.
const CLOSET: &str = "about:blank#crucible-";

async fn tabs(browser: &Browser) -> Result<Vec<BrowserTab>, Failure> {
    let found = browser.call(None, "Target.getTargets", json!({})).await.map_err(failed)?;
    let all = found["targetInfos"].as_array().cloned().unwrap_or_default();
    Ok(all
        .iter()
        .filter(|it| it["type"] == "page" && !it["url"].as_str().is_some_and(|it| it.starts_with(CLOSET)))
        .map(|it| BrowserTab {
            id: text(&it["targetId"]),
            url: text(&it["url"]),
            title: text(&it["title"]),
            opener: text_of(&it["openerId"]),
        })
        .collect())
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

/// What the user wrote into the address bar, as an address: without a scheme, local ones are plain HTTP. The full path
/// of a file is one too.
pub fn address(written: &str) -> String {
    let written = written.trim();
    if std::path::Path::new(written).is_absolute() {
        return file_address(written);
    }
    if written.contains("://") || written.starts_with("about:") || written.starts_with("data:") {
        return written.to_owned();
    }
    let host = written.split(['/', '?', '#']).next().unwrap_or_default();
    // An address like `[::1]` has colons without a port.
    let name = host.rsplit_once(':').filter(|_| !host.ends_with(']')).map_or(host, |(name, _)| name);
    let local =
        matches!(name, "localhost" | "127.0.0.1" | "[::1]" | "0.0.0.0") || name.ends_with(".localhost");
    format!("{}://{written}", if local { "http" } else { "https" })
}

fn file_address(path: &str) -> String {
    use std::fmt::Write;
    // Windows writes full paths in a longer way too.
    let path = path.strip_prefix(r"\\?\").unwrap_or(path);
    let path = if cfg!(windows) { path.replace('\\', "/") } else { path.to_owned() };
    let mut address = String::from(if path.starts_with('/') { "file://" } else { "file:///" });
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || b"/:-._~".contains(&byte) {
            address.push(char::from(byte));
        } else {
            let _ = write!(address, "%{byte:02X}");
        }
    }
    address
}

#[cfg(test)]
mod tests {
    use crucible_proto::{
        Asking, BrowserAnswer, BrowserAsk, BrowserInput, BrowserSeen, BrowserTaken, Channel, FilePiece,
        GivenFile,
    };

    use super::*;

    /// Answers with a page that allows no pictures but its own, and with its icon.
    fn site() -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            // Chromium opens a second connection ahead of time, on which it may never ask anything.
            for stream in listener.incoming().flatten() {
                std::thread::spawn(move || answer(stream));
            }
        });
        format!("http://{address}/")
    }

    fn answer(mut stream: std::net::TcpStream) {
        use std::io::{BufRead, BufReader, Write};
        const ICON: &str = "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'>\
                            <rect width='8' height='8' fill='#0000ff'/></svg>";
        let mut asked = String::new();
        let _ = BufReader::new(&stream).read_line(&mut asked);
        let (kind, body) = match asked.contains("/icon.svg") {
            true => ("image/svg+xml", ICON),
            false => ("text/html", "<title>Site</title><link rel='shortcut icon' href='icon.svg'>"),
        };
        let (rule, long) = ("Content-Security-Policy: default-src 'none'; img-src 'self'", body.len());
        let head = format!("HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {long}\r\n{rule}");
        let _ = write!(stream, "{head}\r\nConnection: close\r\n\r\n{body}");
    }

    #[tokio::test]
    #[ignore = "starts a Chromium"]
    async fn the_icon_of_a_page_is_loaded_and_drawn() {
        let folder = tempfile::tempdir().unwrap();
        let browsers = Browsers::new(folder.path().join("browser"), folder.path().join("shots"));
        let browser = browsers.of(Place::Project(None)).await.unwrap();
        let red = "data:text/html,<link rel=icon href=\"data:image/svg+xml,%253Csvg xmlns='http://www.w3.org/2000/svg' \
                   width='4' height='4'%253E%253Crect width='4' height='4' fill='red'/%253E%253C/svg%253E\">";
        for (url, wanted) in [(site(), [0, 0, 255, 255]), (red.to_owned(), [255, 0, 0, 255])] {
            let made = browser.call(None, "Target.createTarget", json!({ "url": url })).await.unwrap();
            let tab = text(&made["targetId"]);
            let attached = json!({ "targetId": tab, "flatten": true });
            let attached = browser.call(None, "Target.attachToTarget", attached).await.unwrap();
            let reach = Reach { browser: browser.clone(), session: text(&attached["sessionId"]) };
            reach.call("Page.enable", json!({})).await.unwrap();
            let mut left = 20;
            let icon = loop {
                match icon::of(&reach, &tab).await {
                    Some(icon) => break icon,
                    None if left == 0 => panic!("no icon of {url}"),
                    None => left -= 1,
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            };
            let picture = image::load_from_memory(&icon.picture.0).unwrap().to_rgba8();
            assert_eq!(picture.dimensions(), (32, 32));
            assert_eq!(picture.get_pixel(16, 16).0, wanted);
        }
    }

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
        let watched =
            Watched { tab: tab.clone(), channel: 9, width: 400, height: 300, scale: 1.0, answers: true };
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
        // The first pictures can still have the size from before.
        let sized = |it: &BrowserSeen| {
            let BrowserSeen::Picture(jpeg) = it else { return false };
            let picture = image::load_from_memory(jpeg).unwrap();
            (picture.width(), picture.height()) == (400, 300)
        };
        seen(&sized).await;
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
        let modifiers = 0;
        input.send(BrowserInput::Move { x, y }.encode()).unwrap();
        input.send(BrowserInput::Press { x, y, button, clicks, modifiers }.encode()).unwrap();
        input.send(BrowserInput::Release { x, y, button, clicks, modifiers }.encode()).unwrap();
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
        // A dialog holds the page, but not what else is told or done.
        let asking = "data:text/html,<title>Asks</title><body style='margin:0'><button style='position:fixed;inset:0' \
                      onclick=\"document.title = prompt('Name?', 'Ada')\">";
        input.send(BrowserInput::Go { url: asking.into() }.encode()).unwrap();
        seen(&|it: &BrowserSeen| matches!(it, BrowserSeen::Page(page) if page.title == "Asks")).await;
        let press = || {
            input.send(BrowserInput::Press { x, y, button, clicks, modifiers }.encode()).unwrap();
            input.send(BrowserInput::Release { x, y, button, clicks, modifiers }.encode()).unwrap();
        };
        press();
        let BrowserSeen::Asks(Some(BrowserAsk { id, text, what })) =
            seen(&|it: &BrowserSeen| matches!(it, BrowserSeen::Asks(Some(_)))).await
        else {
            panic!()
        };
        assert_eq!((text.as_str(), what), ("Name?", Asking::Prompt { written: "Ada".into() }));
        let answer =
            |id, text: &str| BrowserAnswer { id, accept: true, text: text.into(), ..Default::default() };
        input.send(BrowserInput::Answer(answer(id, "Grace")).encode()).unwrap();
        seen(&|it: &BrowserSeen| matches!(it, BrowserSeen::Asks(None))).await;
        seen(&|it: &BrowserSeen| matches!(it, BrowserSeen::Page(page) if page.title == "Grace")).await;
        // The options of a menu are shown by the window.
        let menu = "data:text/html,<title>Menu</title><body style='margin:0'><select style='position:fixed;inset:0' \
                    onchange='document.title=value'><option>One<option disabled>Two<option>Three";
        input.send(BrowserInput::Go { url: menu.into() }.encode()).unwrap();
        seen(&|it: &BrowserSeen| matches!(it, BrowserSeen::Page(page) if page.title == "Menu")).await;
        press();
        let BrowserSeen::Choices(Some(choices)) =
            seen(&|it: &BrowserSeen| matches!(it, BrowserSeen::Choices(Some(_)))).await
        else {
            panic!()
        };
        let labels: Vec<_> = choices.options.iter().map(|it| (it.label.as_str(), it.disabled)).collect();
        assert_eq!(labels, [("One", false), ("Two", true), ("Three", false)]);
        assert_eq!((choices.chosen, choices.place), (Some(0), [0.0, 0.0, 400.0, 300.0]));
        input.send(BrowserInput::Choose { id: choices.id, at: 2 }.encode()).unwrap();
        seen(&|it: &BrowserSeen| matches!(it, BrowserSeen::Page(page) if page.title == "Three")).await;
        // A file goes in, and one comes out.
        let files = "data:text/html,<title>Files</title><input type=file accept='.txt' style='position:fixed;inset:0' \
                     onchange='files[0].text().then(it => document.title = files[0].name + it)'>";
        input.send(BrowserInput::Go { url: files.into() }.encode()).unwrap();
        seen(&|it: &BrowserSeen| matches!(it, BrowserSeen::Page(page) if page.title == "Files")).await;
        press();
        let BrowserSeen::Asks(Some(ask)) =
            seen(&|it: &BrowserSeen| matches!(it, BrowserSeen::Asks(Some(_)))).await
        else {
            panic!()
        };
        assert_eq!(ask.what, Asking::Files { many: false, accept: ".txt".into() });
        let file =
            GivenFile::Sent { name: "../a.txt".into(), data: crucible_proto::Blob(b" hello".to_vec()) };
        let answer = BrowserAnswer { files: vec![file], ..answer(ask.id, "") };
        input.send(BrowserInput::Answer(answer).encode()).unwrap();
        seen(&|it: &BrowserSeen| matches!(it, BrowserSeen::Page(page) if page.title == "a.txt hello")).await;
        let gives = "data:text/html,<title>Gives</title><a download='b.txt' href='data:text/plain,bye' \
                     style='position:fixed;inset:0'>b";
        input.send(BrowserInput::Go { url: gives.into() }.encode()).unwrap();
        seen(&|it: &BrowserSeen| matches!(it, BrowserSeen::Page(page) if page.title == "Gives")).await;
        press();
        let BrowserSeen::Downloaded(file) =
            seen(&|it: &BrowserSeen| matches!(it, BrowserSeen::Downloaded(_))).await
        else {
            panic!()
        };
        assert_eq!(file.name, "b.txt");
        input.send(BrowserInput::Keep { id: file.id }.encode()).unwrap();
        seen(&|it: &BrowserSeen| *it == BrowserSeen::Piece(FilePiece::More(b"bye".to_vec()))).await;
        seen(&|it: &BrowserSeen| *it == BrowserSeen::Piece(FilePiece::End)).await;
        // What is copied there is told, since the clipboard there is not the user's.
        let written = "data:text/html,<title>Copy</title><input autofocus value='taken' onfocus='select()' \
                       style='position:fixed;inset:0'>";
        input.send(BrowserInput::Go { url: written.into() }.encode()).unwrap();
        seen(&|it: &BrowserSeen| matches!(it, BrowserSeen::Page(page) if page.title == "Copy")).await;
        press();
        for key in ["a", "c"] {
            let (code, number) =
                (format!("Key{}", key.to_uppercase()), u32::from(key.to_uppercase().as_bytes()[0]));
            input.send(BrowserInput::Key { key: key.into(), code, number, modifiers: 2 }.encode()).unwrap();
        }
        seen(&|it: &BrowserSeen| *it == BrowserSeen::Copied("taken".into())).await;
        // Words are found one after the other, however they are written.
        let words = "data:text/html,<title>Words</title><p>One tree</p><p>a TREE</p><script>\
                     document.onselectionchange = () => {\
                       const at = getSelection();\
                       document.title = at.toString() + at.anchorNode.data.length;\
                     }</script>";
        input.send(BrowserInput::Go { url: words.into() }.encode()).unwrap();
        seen(&|it: &BrowserSeen| matches!(it, BrowserSeen::Page(page) if page.title == "Words")).await;
        for (words, back, on, title) in [
            ("tre", false, false, "tre8"),
            ("tree", false, false, "tree8"),
            ("tree", false, true, "TREE6"),
            ("tree", true, true, "tree8"),
        ] {
            input.send(BrowserInput::Find { words: words.into(), back, on }.encode()).unwrap();
            seen(&|it: &BrowserSeen| matches!(it, BrowserSeen::Page(page) if page.title == title)).await;
        }
        for at in [2, 1] {
            input.send(BrowserInput::Find { words: "tree".into(), back: false, on: true }.encode()).unwrap();
            seen(&|it: &BrowserSeen| *it == BrowserSeen::Found(2)).await;
            seen(&|it: &BrowserSeen| *it == BrowserSeen::FoundAt(at)).await;
        }
        input.send(BrowserInput::Find { words: "house".into(), back: false, on: false }.encode()).unwrap();
        seen(&|it: &BrowserSeen| *it == BrowserSeen::Found(0)).await;
        // A login is asked for, and given.
        let site = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = site.local_addr().unwrap().port();
        tokio::spawn(async move {
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            while let Ok((mut stream, _)) = site.accept().await {
                let mut asked = vec![0; 8192];
                let read = stream.read(&mut asked).await.unwrap_or_default();
                let known = String::from_utf8_lossy(&asked[..read]).contains("Basic YWRhOnB3");
                let (state, title) =
                    if known { ("200 OK", "Inside") } else { ("401 Unauthorized", "Outside") };
                let page = format!("<title>{title}</title>");
                let answer = format!(
                    "HTTP/1.1 {state}\r\nWWW-Authenticate: Basic realm=\"Lab\"\r\nContent-Type: text/html\r\n\
                     Content-Length: {}\r\nConnection: close\r\n\r\n{page}",
                    page.len()
                );
                let _ = stream.write_all(answer.as_bytes()).await;
            }
        });
        input.send(BrowserInput::Go { url: format!("127.0.0.1:{port}") }.encode()).unwrap();
        let BrowserSeen::Asks(Some(ask)) =
            seen(&|it: &BrowserSeen| matches!(it, BrowserSeen::Asks(Some(_)))).await
        else {
            panic!()
        };
        assert_eq!(ask.what, Asking::Login { proxy: false, realm: "Lab".into() });
        let login = BrowserAnswer {
            id: ask.id,
            accept: true,
            text: "ada".into(),
            password: "pw".into(),
            files: Vec::new(),
        };
        input.send(BrowserInput::Answer(login).encode()).unwrap();
        seen(&|it: &BrowserSeen| matches!(it, BrowserSeen::Page(page) if page.title == "Inside")).await;
        // With Ctrl, or Cmd on macOS, a link opens in a tab behind this one, and so it does with the middle button.
        let link = |more: &str| {
            format!(
                "data:text/html,<title>Links{more}</title><a {more} style='position:fixed;inset:0' href='about:blank'>on"
            )
        };
        input.send(BrowserInput::Go { url: link("") }.encode()).unwrap();
        seen(&|it: &BrowserSeen| matches!(it, BrowserSeen::Page(page) if page.title == "Links")).await;
        let (left, middle) = (button, crucible_proto::PointerButton::Middle);
        let new = if cfg!(target_os = "macos") { 4 } else { 2 };
        let click = |button, modifiers| {
            input.send(BrowserInput::Press { x, y, button, clicks, modifiers }.encode()).unwrap();
            input.send(BrowserInput::Release { x, y, button, clicks, modifiers }.encode()).unwrap();
        };
        let act = |act| browsers.act(Place::Project(None), act);
        let Reply::Browser { tabs: before, .. } = act(BrowserAct::List).await.unwrap() else { panic!() };
        let is_new = |it: &&BrowserTab| before.iter().all(|had| had.id != it.id);
        for (button, modifiers) in [(left, new), (middle, 0)] {
            click(button, modifiers);
            let opened =
                |it: &BrowserSeen| matches!(it, BrowserSeen::Tabs(all) if all.iter().any(|it| is_new(&it)));
            let BrowserSeen::Tabs(all) = seen(&opened).await else { panic!() };
            let new = all.iter().find(is_new).unwrap().id.clone();
            act(BrowserAct::Close { tab: new }).await.unwrap();
            seen(&|it: &BrowserSeen| matches!(it, BrowserSeen::Tabs(all) if all.len() == before.len())).await;
        }
        // One that the page itself opens comes to the front, and says where it is from.
        input.send(BrowserInput::Go { url: link("target=_blank") }.encode()).unwrap();
        seen(&|it: &BrowserSeen| matches!(it, BrowserSeen::Page(page) if page.title == "Linkstarget=_blank"))
            .await;
        click(left, 0);
        let BrowserSeen::Opened(new) = seen(&|it: &BrowserSeen| matches!(it, BrowserSeen::Opened(_))).await
        else {
            panic!()
        };
        let Reply::Browser { tabs: all, .. } = act(BrowserAct::List).await.unwrap() else { panic!() };
        assert_eq!(all.iter().find(|it| it.id == new).unwrap().opener.as_ref(), Some(&tab));
        act(BrowserAct::Close { tab: new }).await.unwrap();
        // The user takes a picture, and records the page while agents leave it alone. Both come like a download.
        let there = |it: &BrowserSeen| matches!(it, BrowserSeen::Taken(BrowserTaken::There { .. }));
        input.send(BrowserInput::Shoot.encode()).unwrap();
        let BrowserSeen::Taken(BrowserTaken::There { file, path, film: false, .. }) = seen(&there).await
        else {
            panic!()
        };
        assert!(file.name.starts_with("screenshot-") && file.name.ends_with(".png"), "{}", file.name);
        let png = std::fs::read(path).unwrap();
        input.send(BrowserInput::Keep { id: file.id }.encode()).unwrap();
        let mut came = Vec::new();
        loop {
            match seen(&|it: &BrowserSeen| matches!(it, BrowserSeen::Piece(_))).await {
                BrowserSeen::Piece(FilePiece::More(bytes)) => came.extend(bytes),
                BrowserSeen::Piece(FilePiece::End) => break,
                _ => panic!(),
            }
        }
        assert!(came == png && png.starts_with(b"\x89PNG"));
        for _ in 0..2 {
            input.send(BrowserInput::Film { on: true }.encode()).unwrap();
            seen(&|it: &BrowserSeen| *it == BrowserSeen::Taken(BrowserTaken::Films)).await;
        }
        let stops = browsers.tool(Place::Project(None), "browser_record_stop", &json!({})).await;
        assert!(stops.is_err(), "it is the user's");
        input.send(BrowserInput::Film { on: false }.encode()).unwrap();
        let BrowserSeen::Taken(BrowserTaken::There { path, film: true, cut: false, .. }) = seen(&there).await
        else {
            panic!()
        };
        assert!(std::fs::metadata(path).unwrap().len() > 0);
        input.send(BrowserInput::Film { on: false }.encode()).unwrap();
        seen(&|it: &BrowserSeen| matches!(it, BrowserSeen::Taken(BrowserTaken::Failed { .. }))).await;
        // One whose tab goes is forgotten.
        let act = |act| browsers.act(Place::Project(None), act);
        let Reply::Browser { opened: Some(gone), .. } =
            act(BrowserAct::Open { url: "data:text/html,Gone".into() }).await.unwrap()
        else {
            panic!()
        };
        assert_eq!(
            browsers.take(Place::Project(None), &gone, taken::Take::Film).await.0,
            BrowserTaken::Films
        );
        act(BrowserAct::Close { tab: gone.clone() }).await.unwrap();
        assert!(browsers.films.lock().await.is_empty());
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
        drop(Watching { browsers: browsers.clone(), place: watched, tab: String::new() });
        assert_eq!(browsers.used_at()[&watched].1, 0);
    }

    #[test]
    fn a_written_address_gets_a_scheme() {
        assert_eq!(address("localhost:3000"), "http://localhost:3000");
        assert_eq!(address(" 127.0.0.1:8080/api?x=1 "), "http://127.0.0.1:8080/api?x=1");
        assert_eq!(address("app.localhost/"), "http://app.localhost/");
        assert_eq!(address("[::1]/a:b"), "http://[::1]/a:b");
        assert_eq!(address("[::1]:3000"), "http://[::1]:3000");
        assert_eq!(address("example.com"), "https://example.com");
        assert_eq!(address("http://example.com"), "http://example.com");
        assert_eq!(address("about:blank"), "about:blank");
        let (path, file) = if cfg!(windows) {
            (r"C:\my site\ä#1.html", "file:///C:/my%20site/%C3%A4%231.html")
        } else {
            ("/my site/ä#1.html", "file:///my%20site/%C3%A4%231.html")
        };
        assert_eq!(address(path), file);
    }
}
