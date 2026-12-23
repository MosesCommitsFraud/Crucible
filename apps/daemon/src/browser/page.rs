//! One tab as a window watches it: its pictures and what changes there go out, what the user does comes in.

use std::collections::HashMap;
use std::io::Read;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use crucible_browser::{Browser, Event, Frame};
use crucible_proto::{
    BrowserDownload, BrowserInput, BrowserPage, BrowserSaid, BrowserSeen, BrowserTaken, BrowserWish, Channel,
    Failure, FilePiece,
};
use serde_json::{Value, json};
use tokio::sync::{Mutex, broadcast, mpsc};

use super::asks::Asks;
use super::hands::Hands;
use super::stays::Dialogs;
use super::taken::Take;
use super::{Watched, Watching, failed, is_bad, said, tabs, text, text_of};
use crate::connection::Out;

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

/// A page that waits for an answer runs no script, and nothing here may wait with it for longer.
const SOON: Duration = Duration::from_millis(500);
/// A downloaded file is sent in pieces of this size.
const PIECE: usize = 1024 * 1024;

/// A page as Chromium can be asked about it.
#[derive(Clone)]
pub(super) struct Reach {
    pub browser: Arc<Browser>,
    pub session: String,
}

impl Reach {
    pub async fn call(&self, method: &str, params: Value) -> Result<Value, Failure> {
        self.browser.call(Some(&self.session), method, params).await.map_err(failed)
    }

    /// The same, if the page answers at once.
    pub async fn soon(&self, method: &str, params: Value) -> Option<Value> {
        tokio::time::timeout(SOON, self.call(method, params)).await.ok()?.ok()
    }

    /// The text a script gives, if the page answers at once.
    async fn read(&self, script: &str) -> Option<String> {
        let read = json!({ "expression": script, "returnByValue": true });
        Some(text(&self.soon("Runtime.evaluate", read).await?["result"]["value"]))
    }
}

/// The way to the window.
#[derive(Clone)]
pub(super) struct Teller {
    channel: Channel,
    outgoing: mpsc::WeakSender<Out>,
}

impl Teller {
    /// `None` says the tab ended. Says whether the window is still there.
    pub async fn tell(&self, seen: Option<BrowserSeen>) -> bool {
        let Some(outgoing) = self.outgoing.upgrade() else { return false };
        let payload = seen.map(|it| it.encode()).unwrap_or_default();
        outgoing.send(Out::Frame(crucible_proto::Frame { channel: self.channel, payload })).await.is_ok()
    }
}

/// What a window that watches a tab hears of an agent there.
#[derive(Clone, Debug)]
pub(super) struct Told {
    pub tab: String,
    pub seen: BrowserSeen,
}

/// What a page hears.
pub(super) struct Heard {
    pub events: mpsc::UnboundedReceiver<Event>,
    /// About the whole browser.
    pub all: mpsc::UnboundedReceiver<Event>,
    pub told: broadcast::Receiver<Told>,
    /// From the window.
    pub taken: mpsc::UnboundedReceiver<Vec<u8>>,
}

pub(super) struct Page {
    reach: Reach,
    tab: String,
    teller: Teller,
    asks: Asks,
    loading: bool,
    /// The address that did not come, while Chromium shows its own page about that.
    lost: Option<String>,
    /// Where files go that pages give, and the names of those.
    downloads: PathBuf,
    names: HashMap<String, String>,
    /// Where the pictures and recordings are that the user took here.
    taken: Arc<Mutex<HashMap<String, PathBuf>>>,
    watching: Watching,
}

/// The window or the tab is gone.
struct Over;

impl Page {
    /// Prepares the tab to be watched, and says what the user does there.
    pub async fn new(
        reach: Reach,
        watched: Watched,
        outgoing: mpsc::WeakSender<Out>,
        (downloads, given): (PathBuf, PathBuf),
        watching: Watching,
        dialogs: Dialogs,
    ) -> Result<(Self, Hands), Failure> {
        let teller = Teller { channel: Channel(watched.channel), outgoing };
        let hands = Hands::new(reach.clone(), teller.clone(), (watched.width, watched.height, watched.scale));
        reach.call("Page.enable", json!({})).await?;
        // A title a script sets is not always told by Chromium, so the page tells it.
        reach.call("Runtime.enable", json!({})).await?;
        // Also what the page said before: Chromium keeps it until it is asked.
        reach.call("Log.enable", json!({})).await?;
        reach.call("Runtime.addBinding", json!({ "name": TITLE_TOLD })).await?;
        reach.call("Page.addScriptToEvaluateOnNewDocument", json!({ "source": TELL_TITLE })).await?;
        reach.call("Runtime.evaluate", json!({ "expression": TELL_TITLE })).await?;
        let mut asks = Asks::new((watched.tab.clone(), reach.clone()), given, watched.answers, dialogs);
        asks.begin().await?;
        hands.begin().await?;
        let page = Self {
            reach,
            tab: watched.tab,
            teller,
            asks,
            loading: false,
            lost: None,
            downloads,
            names: HashMap::new(),
            taken: Arc::default(),
            watching,
        };
        Ok((page, hands))
    }

    async fn page(&self) -> Result<BrowserPage, Failure> {
        let info =
            self.reach.browser.call(None, "Target.getTargetInfo", json!({ "targetId": self.tab })).await;
        let info = info.map_err(failed)?;
        // Chromium's own title of the tab can lag behind the page's.
        let stands = self.asks.stands();
        let title = if stands { None } else { self.reach.read("document.title").await };
        let title = title.filter(|it| !it.is_empty());
        // After the title, so that a new page never comes with the history of the one before.
        let history = self.reach.call("Page.getNavigationHistory", json!({})).await?;
        let at = history["currentIndex"].as_u64().unwrap_or_default();
        let count = history["entries"].as_array().map_or(0, Vec::len) as u64;
        let failed = match &self.lost {
            Some(_) => Some(self.reach.read(ERROR_CODE).await.unwrap_or_default()),
            None => None,
        };
        Ok(BrowserPage {
            failed,
            url: self.lost.clone().unwrap_or_else(|| text(&info["targetInfo"]["url"])),
            title: title.unwrap_or_else(|| text(&info["targetInfo"]["title"])),
            loading: self.loading,
            back: at > 0,
            forward: at + 1 < count,
        })
    }

    async fn tell(&self, seen: BrowserSeen) -> Result<(), Over> {
        if self.teller.tell(Some(seen)).await { Ok(()) } else { Err(Over) }
    }

    async fn tell_page(&self) -> Result<(), Over> {
        match self.page().await {
            Ok(page) => self.tell(BrowserSeen::Page(page)).await,
            Err(_) => Ok(()),
        }
    }

    /// Passes pictures and changes of the page on until either side ends. Then an empty frame tells the window.
    pub async fn show(mut self, hands: Hands, mut heard: Heard, wish: Option<BrowserWish>) {
        let (hand, given) = mpsc::unbounded_channel();
        tokio::spawn(hands.work(given));
        if let Ok(all) = self.reach.call("Page.getFrameTree", json!({})).await {
            self.lost = text_of(&all["frameTree"]["frame"]["unreachableUrl"]);
        }
        let mut told = self.tell_page().await;
        self.look_for_icon();
        if let Some(asks) = self.asks.now() {
            told = self.tell(BrowserSeen::Asks(Some(asks))).await;
        }
        if let Some(wish) = wish {
            told = self.tell(BrowserSeen::Wish(wish)).await;
        }
        // It goes on while the user looks at another tab.
        if self.watching.browsers.films_for_user(&self.tab).await {
            told = self.tell(BrowserSeen::Taken(BrowserTaken::Films)).await;
        }
        while told.is_ok() {
            told = tokio::select! {
                event = heard.events.recv() => match event {
                    Some(event) => self.hear(&event).await,
                    None => Err(Over),
                },
                event = heard.all.recv() => match event {
                    Some(event) => self.hear_browser(&event).await,
                    None => Err(Over),
                },
                told = heard.told.recv() => match told {
                    Ok(it) if it.tab == self.tab => self.tell(it.seen).await,
                    _ => Ok(()),
                },
                bytes = heard.taken.recv() => match bytes.as_deref().map(BrowserInput::decode) {
                    Some(Some(input)) => self.take(input, &hand).await,
                    Some(None) => Ok(()),
                    None => Err(Over),
                },
            };
        }
        self.teller.tell(None).await;
        self.asks.end().await;
        self.reach.browser.forget(&self.reach.session);
        let detached = json!({ "sessionId": self.reach.session });
        let _ = self.reach.browser.call(None, "Target.detachFromTarget", detached).await;
    }

    /// Beside everything else, as the site may take its time to give it.
    fn look_for_icon(&self) {
        if self.lost.is_some() || self.asks.stands() {
            return;
        }
        let (reach, tab, teller) = (self.reach.clone(), self.tab.clone(), self.teller.clone());
        tokio::spawn(async move {
            if let Some(icon) = super::icon::of(&reach, &tab).await {
                teller.tell(Some(BrowserSeen::Icon(icon))).await;
            }
        });
    }

    /// Beside everything else, as a page that is busy gives its picture late.
    fn have_taken(&self, wish: Take) {
        let (browsers, place) = (self.watching.browsers.clone(), self.watching.place);
        let (tab, files, teller) = (self.tab.clone(), self.taken.clone(), self.teller.clone());
        tokio::spawn(async move {
            let (taken, path) = browsers.take(place, &tab, wish).await;
            if let (BrowserTaken::There { file, .. }, Some(path)) = (&taken, path) {
                files.lock().await.insert(file.id.clone(), path);
            }
            teller.tell(Some(BrowserSeen::Taken(taken))).await;
        });
    }

    async fn hear(&mut self, event: &Event) -> Result<(), Over> {
        if let Some(frame) = Frame::of(event) {
            let Ok(frame) = frame else { return Ok(()) };
            let _ = self.reach.call("Page.screencastFrameAck", json!({ "sessionId": frame.ack })).await;
            return self.tell(BrowserSeen::Picture(frame.jpeg)).await;
        }
        if let Some((level, text)) = said(event) {
            return match is_bad(&level) {
                true => self.tell(BrowserSeen::Said(BrowserSaid { level, text })).await,
                false => Ok(()),
            };
        }
        if self.asks.hear(event).await {
            return self.tell(BrowserSeen::Asks(self.asks.now())).await;
        }
        let main = event.params["frame"]["parentId"].is_null();
        let changed = match event.method.as_str() {
            "Page.frameNavigated" if main => {
                self.lost = text_of(&event.params["frame"]["unreachableUrl"]);
                self.tell(BrowserSeen::Loaded).await?;
                self.tell(BrowserSeen::Choices(None)).await?;
                if self.asks.left().await {
                    self.tell(BrowserSeen::Asks(self.asks.now())).await?;
                }
                true
            }
            "Page.frameStartedLoading" => {
                self.loading = true;
                true
            }
            "Page.frameStoppedLoading" | "Page.loadEventFired" => {
                self.loading = false;
                if event.method == "Page.loadEventFired" {
                    self.look_for_icon();
                }
                true
            }
            "Page.navigatedWithinDocument" | "Page.domContentEventFired" => true,
            "Runtime.bindingCalled" => event.params["name"] == TITLE_TOLD,
            "Inspector.detached" | "Target.detachedFromTarget" => return Err(Over),
            _ => false,
        };
        if changed { self.tell_page().await } else { Ok(()) }
    }

    async fn hear_browser(&mut self, event: &Event) -> Result<(), Over> {
        let params = &event.params;
        let about = &params["targetInfo"];
        match event.method.as_str() {
            "Browser.downloadWillBegin" => {
                self.names.insert(text(&params["guid"]), text(&params["suggestedFilename"]));
                return Ok(());
            }
            "Browser.downloadProgress" if params["state"] == "completed" => {
                let id = text(&params["guid"]);
                let Some(name) = self.names.get(&id).cloned() else { return Ok(()) };
                return self.tell(BrowserSeen::Downloaded(BrowserDownload { id, name })).await;
            }
            "Target.targetCreated" | "Target.targetDestroyed" | "Target.targetInfoChanged" => {}
            _ => return Ok(()),
        }
        if (about["type"] == "page" || event.method == "Target.targetDestroyed")
            && let Ok(all) = tabs(&self.reach.browser).await
        {
            self.tell(BrowserSeen::Tabs(all)).await?;
        }
        let tab = if about.is_null() { &params["targetId"] } else { &about["targetId"] };
        let own = tab.as_str() == Some(self.tab.as_str());
        match event.method.as_str() {
            "Target.targetDestroyed" if own => Err(Over),
            "Target.targetInfoChanged" if own => self.tell_page().await,
            "Target.targetCreated" if about["openerId"] == self.tab && about["type"] == "page" => {
                self.tell(BrowserSeen::Opened(text(tab))).await
            }
            _ => Ok(()),
        }
    }

    async fn take(
        &mut self,
        input: BrowserInput,
        hand: &mpsc::UnboundedSender<BrowserInput>,
    ) -> Result<(), Over> {
        match input {
            BrowserInput::Answer(answer) => {
                if self.asks.answer(answer).await {
                    self.tell(BrowserSeen::Asks(self.asks.now())).await?;
                }
            }
            BrowserInput::Keep { id } if self.names.contains_key(&id) => {
                tokio::spawn(send_file(self.downloads.join(id), self.teller.clone()));
            }
            BrowserInput::Keep { id } => match self.taken.lock().await.get(&id).cloned() {
                Some(path) => drop(tokio::spawn(send_file(path, self.teller.clone()))),
                None => self.tell(BrowserSeen::Piece(FilePiece::Failed)).await?,
            },
            // The page stands still, and would do all of it at once later.
            BrowserInput::Move { .. }
            | BrowserInput::Press { .. }
            | BrowserInput::Release { .. }
            | BrowserInput::Wheel { .. }
            | BrowserInput::Write { .. }
            | BrowserInput::Key { .. }
                if self.asks.stands() => {}
            BrowserInput::Shoot => self.have_taken(Take::Picture),
            BrowserInput::Film { on } => self.have_taken(if on { Take::Film } else { Take::Filmed }),
            input => {
                let goes = matches!(
                    input,
                    BrowserInput::Go { .. }
                        | BrowserInput::Back
                        | BrowserInput::Forward
                        | BrowserInput::Reload
                        | BrowserInput::ReloadAll
                        | BrowserInput::Stop
                );
                if goes && self.asks.end().await {
                    self.tell(BrowserSeen::Asks(self.asks.now())).await?;
                }
                let _ = hand.send(input);
            }
        }
        Ok(())
    }
}

async fn send_file(path: PathBuf, teller: Teller) {
    let sent = async {
        let mut file = std::fs::File::open(&path)?;
        loop {
            let mut piece = Vec::new();
            if (&mut file).take(PIECE as u64).read_to_end(&mut piece)? == 0 {
                return std::io::Result::Ok(());
            }
            if !teller.tell(Some(BrowserSeen::Piece(FilePiece::More(piece)))).await {
                return Ok(());
            }
        }
    };
    let end = if sent.await.is_ok() { FilePiece::End } else { FilePiece::Failed };
    teller.tell(Some(BrowserSeen::Piece(end))).await;
}
