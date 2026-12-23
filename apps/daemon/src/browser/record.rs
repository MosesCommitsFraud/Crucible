//! Videos of a tab that agents make. A second page of the same Chromium, which nobody sees, turns the pictures into
//! one, so nothing else is needed for it.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use crucible_browser::{Browser, Event};
use crucible_proto::{BrowserSeen, Failure, FailureKind, Videos};
use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::sync::{broadcast, watch};
use tokio::task::JoinHandle;

use super::agents::{Tab, attach, new_file};
use super::page::{Reach, Told};
use super::{Place, failed};

/// The page that makes the video. It is no tab of the user's.
const ENCODER: &str = "about:blank#crucible-encoder";
const RECORDER: &str = include_str!("record.js");
/// Tells what is pressed in a page, from a world of its own that the page does not see.
const INPUT: &str = include_str!("input.js");
const WORLD: &str = "crucible-input";
const INPUT_TOLD: &str = "crucibleInput";
/// No larger, so that an agent can still give it to its model.
const MOST: usize = 50 * 1024 * 1024;
const QUALITY: u8 = 90;
/// A page that stands still or is gone gives no last picture.
const LAST: Duration = Duration::from_secs(2);

/// The newest picture of the page as Chromium gave it, and how many points wide the page is.
type Newest = Option<(String, f64)>;

pub(super) struct Recording {
    pub place: Place,
    pub tab: String,
    /// The user ends it, not an agent.
    pub by_user: bool,
    encoder: Reach,
    context: String,
    /// The way to the tab that gives the pictures.
    hand: Reach,
    work: JoinHandle<()>,
}

async fn run(encoder: &Reach, script: String) -> Result<Value, Failure> {
    let ran = json!({ "expression": script, "returnByValue": true, "awaitPromise": true });
    let ran = encoder.call("Runtime.evaluate", ran).await?;
    match ran.get("exceptionDetails") {
        Some(thrown) => Err(failed(thrown["exception"]["description"].as_str().unwrap_or("no video"))),
        None => Ok(ran["result"]["value"].clone()),
    }
}

/// Whether there was still room for it.
async fn frame(encoder: &Reach, (jpeg, points): &(String, f64)) -> Result<bool, Failure> {
    // Chromium gives base64, which needs no escaping.
    let taken = run(encoder, format!("crucible.frame('{jpeg}', {points})")).await?;
    Ok(taken == true)
}

/// Has the page tell what is pressed, now and after it goes elsewhere.
async fn hear_input(hand: &Reach) -> Result<(), Failure> {
    hand.call("Page.enable", json!({})).await?;
    hand.call("Runtime.enable", json!({})).await?;
    let binding = json!({ "name": INPUT_TOLD, "executionContextName": WORLD });
    hand.call("Runtime.addBinding", binding).await?;
    let source = format!("({INPUT})({})", cfg!(target_os = "macos"));
    let script = json!({ "source": source, "worldName": WORLD, "runImmediately": true });
    hand.call("Page.addScriptToEvaluateOnNewDocument", script).await.map(drop)
}

/// What there is to show of it, if the user wants to see that kind.
fn wanted(told: &Value, videos: Videos) -> Option<Value> {
    let told: Value = serde_json::from_str(told.as_str()?).ok()?;
    let is_key = told.get("key").is_some() || told.get("up").is_some();
    (if is_key { videos.keys } else { videos.presses }).then_some(told)
}

/// Takes pictures and says at once that they came: Chromium would wait with the next one. The slower encoder gets
/// the newest.
async fn take(
    hand: Reach,
    encoder: Reach,
    videos: Videos,
    mut heard: UnboundedReceiver<Event>,
    newest: watch::Sender<Newest>,
) {
    while let Some(event) = heard.recv().await {
        if event.method == "Runtime.bindingCalled"
            && event.params["name"] == INPUT_TOLD
            && let Some(told) = wanted(&event.params["payload"], videos)
        {
            let _ = run(&encoder, format!("crucible.input({told})")).await;
        }
        if event.method != "Page.screencastFrame" {
            continue;
        }
        let ack = json!({ "sessionId": event.params["sessionId"] });
        if hand.call("Page.screencastFrameAck", ack).await.is_err() {
            return;
        }
        if let Some(jpeg) = event.params["data"].as_str() {
            let points = event.params["metadata"]["deviceWidth"].as_f64().unwrap_or(1280.0);
            newest.send_replace(Some((jpeg.to_owned(), points)));
        }
    }
}

async fn encode(
    encoder: Reach,
    tab: String,
    rings: bool,
    mut newest: watch::Receiver<Newest>,
    mut told: broadcast::Receiver<Told>,
) {
    loop {
        tokio::select! {
            changed = newest.changed() => {
                if changed.is_err() {
                    return;
                }
                let picture = newest.borrow_and_update().clone();
                if let Some(picture) = picture
                    && frame(&encoder, &picture).await == Ok(false)
                {
                    return;
                }
            }
            seen = told.recv() => match seen {
                Ok(Told { tab: there, seen: BrowserSeen::Agent(at) }) if there == tab => {
                    let _ = run(&encoder, format!("crucible.cursor({}, {}, {})", at.x, at.y, at.click && rings)).await;
                }
                Err(broadcast::error::RecvError::Closed) => return,
                _ => {}
            },
        }
    }
}

impl Tab {
    async fn picture(&self) -> Result<(String, f64), Failure> {
        let points = self.run("innerWidth").await?.as_f64().unwrap_or(1280.0);
        let asked = json!({ "format": "jpeg", "quality": QUALITY });
        let taken = self.call("Page.captureScreenshot", asked).await?;
        Ok((taken["data"].as_str().unwrap_or_default().to_owned(), points))
    }

    pub(super) async fn record(&self, place: Place, videos: Videos) -> Result<Recording, Failure> {
        let browser = self.reach.browser.clone();
        let made = browser.call(None, "Target.createBrowserContext", json!({})).await.map_err(failed)?;
        let context = made["browserContextId"].as_str().unwrap_or_default().to_owned();
        let recording = self.record_in(&browser, &context, place, videos).await;
        if recording.is_err() {
            dispose(&browser, &context).await;
        }
        recording
    }

    async fn record_in(
        &self,
        browser: &Arc<Browser>,
        context: &str,
        place: Place,
        videos: Videos,
    ) -> Result<Recording, Failure> {
        let page = json!({ "url": ENCODER, "browserContextId": context, "background": true });
        let made = browser.call(None, "Target.createTarget", page).await.map_err(failed)?;
        let session = attach(browser, made["targetId"].as_str().unwrap_or_default()).await?;
        let encoder = Reach { browser: browser.clone(), session };
        run(&encoder, format!("({RECORDER})({}, {MOST})", videos.rate())).await?;
        // One that is stopped at once has a picture as well.
        frame(&encoder, &self.picture().await?).await?;
        let (hand, heard) = self.apart().await?;
        let (newest, taken) = watch::channel(None);
        tokio::spawn(take(hand.clone(), encoder.clone(), videos, heard, newest));
        let work = tokio::spawn(encode(
            encoder.clone(),
            self.id.clone(),
            !videos.presses,
            taken,
            self.told.subscribe(),
        ));
        if videos.keys || videos.presses {
            hear_input(&hand).await?;
        }
        let format = json!({ "format": "jpeg", "quality": QUALITY, "everyNthFrame": 1 });
        hand.call("Page.startScreencast", format).await?;
        let (tab, context) = (self.id.clone(), context.to_owned());
        Ok(Recording { place, tab, by_user: false, encoder, context, hand, work })
    }
}

async fn dispose(browser: &Browser, context: &str) {
    let gone = json!({ "browserContextId": context });
    let _ = browser.call(None, "Target.disposeBrowserContext", gone).await;
}

impl Recording {
    /// Its browser ended.
    pub fn is_over(&self) -> bool {
        self.encoder.browser.is_gone()
    }

    /// The video as a file in `folder`, and whether it was cut off because it got too large. Without `tab` if that
    /// is closed.
    pub async fn stop(mut self, tab: Option<&Tab>, folder: &Path) -> Result<(PathBuf, bool), Failure> {
        let written = self.written(tab, folder).await;
        self.forget().await;
        written
    }

    /// Ends it without a video.
    pub async fn forget(self) {
        self.work.abort();
        self.encoder.browser.forget(&self.encoder.session);
        dispose(&self.encoder.browser, &self.context).await;
    }

    async fn written(&mut self, tab: Option<&Tab>, folder: &Path) -> Result<(PathBuf, bool), Failure> {
        match tab {
            Some(tab) => tab.leave(self.hand.clone()).await,
            None => self.hand.browser.forget(&self.hand.session),
        }
        // Without the way to the tab it ends by itself, after the pictures that came.
        let _ = tokio::time::timeout(LAST, &mut self.work).await;
        // Chromium does not always send what was painted last.
        if let Some(tab) = tab
            && let Ok(Ok(last)) = tokio::time::timeout(LAST, tab.picture()).await
        {
            let _ = frame(&self.encoder, &last).await;
        }
        let done = run(&self.encoder, "crucible.stop()".into()).await?;
        let count = done["count"].as_u64().unwrap_or_default();
        if count == 0 {
            return Err(Failure::new(FailureKind::Conflict, "the recording has no pictures"));
        }
        let mut video = Vec::new();
        for at in 0..count {
            let chunk = run(&self.encoder, format!("crucible.chunk({at})")).await?;
            video.extend(STANDARD.decode(chunk.as_str().unwrap_or_default()).map_err(failed)?);
        }
        let mp4 = done["mime"].as_str().is_some_and(|it| it.starts_with("video/mp4"));
        let path = new_file(folder, &self.tab, if mp4 { "mp4" } else { "webm" })?;
        std::fs::write(&path, video).map_err(failed)?;
        Ok((path, done["full"] == true))
    }
}
