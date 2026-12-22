//! Pictures of pages that agents wrote. A browser of its own draws them, which keeps nothing.

use std::time::Duration;

use base64::Engine;
use crucible_browser::{Browser, Event};
use crucible_proto::{Failure, FailureKind};
use serde_json::{Value, json};

use super::{Browsers, DRAWN, Place, address, failed};

/// A page is at least and at most so many points high.
const HEIGHTS: (u32, u32) = (80, 20_000);
/// So much of it is one picture. No graphics card takes one of any height.
const PART: u32 = 1_000;
/// For a page that never comes to rest.
const LONGEST: Duration = Duration::from_secs(10);
/// So many of its complaints are told.
const MOST_SAID: usize = 20;

/// Nobody is there to answer these, and the page would wait.
const NOBODY: &str =
    "window.alert = window.confirm = window.prompt = window.print = window.open = () => null";
/// The height of the page once it has loaded and no longer changes.
const HEIGHT: &str = "(async () => {
    const wait = (time) => new Promise((done) => setTimeout(done, time));
    if (document.readyState !== 'complete')
        await Promise.race([new Promise((done) => addEventListener('load', done)), wait(4000)]);
    await Promise.race([document.fonts.ready, wait(1000)]);
    const height = () => Math.ceil(document.documentElement.getBoundingClientRect().height);
    let last = height();
    for (let round = 0; round < 8; round++) {
        await wait(150);
        const now = height();
        if (now === last && round > 0) break;
        last = now;
    }
    return height();
})()";

/// How high the window seems to be to a file of the user.
const WINDOW: u32 = 800;

/// Where a page comes from.
#[derive(Clone, Copy)]
pub enum Source<'a> {
    Text(&'a str),
    /// The full path of a file.
    File(&'a str),
}

impl Source<'_> {
    fn height(self) -> u32 {
        match self {
            Self::Text(_) => HEIGHTS.0,
            Self::File(_) => WINDOW,
        }
    }
}

pub struct Drawn {
    /// PNGs from the top down, with nothing where the page has no ground.
    pub parts: Vec<Vec<u8>>,
    pub height: u32,
    /// What went wrong in it.
    pub said: Vec<String>,
}

impl Browsers {
    /// Draws a page as wide as `width`, whole.
    pub async fn draw(&self, source: Source<'_>, width: u32) -> Result<Drawn, Failure> {
        let _turn = self.drawing.acquire().await.map_err(failed)?;
        let browser = self.of(Place::Pages).await?;
        let session = browser.page(width, source.height(), DRAWN).await.map_err(failed)?;
        let heard = browser.listen(&session);
        let drawn = tokio::time::timeout(LONGEST, take(&browser, &session, source, width, heard)).await;
        browser.forget(&session);
        if let Ok(drawn) = drawn {
            let _ = browser.call(Some(&session), "Page.close", json!({})).await;
            return drawn.map_err(failed);
        }
        // Its script may never end, and then it does not close by itself.
        self.running.lock().await.remove(&Place::Pages);
        browser.close().await;
        Err(Failure::new(FailureKind::Invalid, "the page did not come to rest in 10 seconds"))
    }
}

async fn take(
    browser: &Browser,
    session: &str,
    source: Source<'_>,
    width: u32,
    mut heard: tokio::sync::mpsc::UnboundedReceiver<Event>,
) -> anyhow::Result<Drawn> {
    let ask = |method: &'static str, params: Value| browser.call(Some(session), method, params);
    ask("Runtime.enable", json!({})).await?;
    ask("Log.enable", json!({})).await?;
    match source {
        Source::Text(html) => {
            let nothing = json!({ "color": { "r": 0, "g": 0, "b": 0, "a": 0 } });
            ask("Emulation.setDefaultBackgroundColorOverride", nothing).await?;
            ask("Runtime.evaluate", json!({ "expression": NOBODY })).await?;
            let tree = ask("Page.getFrameTree", json!({})).await?;
            let frame = &tree["frameTree"]["frame"]["id"];
            ask("Page.setDocumentContent", json!({ "frameId": frame, "html": html })).await?;
        }
        Source::File(path) => {
            ask("Page.addScriptToEvaluateOnNewDocument", json!({ "source": NOBODY })).await?;
            ask("Page.navigate", json!({ "url": address(path) })).await?;
        }
    }
    let found = json!({ "expression": HEIGHT, "awaitPromise": true, "returnByValue": true });
    let found = ask("Runtime.evaluate", found).await?;
    let height = found["result"]["value"].as_f64().unwrap_or_default() as u32;
    let height = height.clamp(HEIGHTS.0, HEIGHTS.1);
    // One that goes by the height of the window would become another with another height.
    if matches!(source, Source::Text(_)) {
        let size = json!({
            "width": width, "height": height.min(PART), "deviceScaleFactor": DRAWN, "mobile": false,
        });
        ask("Emulation.setDeviceMetricsOverride", size).await?;
    }
    let mut parts = Vec::new();
    for top in (0..height).step_by(PART as usize) {
        let clip = json!({ "x": 0, "y": top, "width": width, "height": PART.min(height - top), "scale": 1 });
        let wanted = json!({ "format": "png", "clip": clip, "captureBeyondViewport": true });
        let taken = ask("Page.captureScreenshot", wanted).await?;
        let data = taken["data"].as_str().unwrap_or_default();
        parts.push(base64::engine::general_purpose::STANDARD.decode(data)?);
    }
    let mut said = Vec::new();
    while let Ok(event) = heard.try_recv() {
        said.extend(complaint(&event));
    }
    said.truncate(MOST_SAID);
    Ok(Drawn { parts, height, said })
}

/// What the page itself or Chromium says is wrong.
fn complaint(event: &Event) -> Option<String> {
    let it = &event.params;
    match event.method.as_str() {
        "Runtime.exceptionThrown" => {
            let details = &it["exceptionDetails"];
            let said = details["exception"]["description"].as_str().or(details["text"].as_str())?;
            Some(said.lines().next()?.to_owned())
        }
        "Runtime.consoleAPICalled" if matches!(it["type"].as_str(), Some("error" | "warning")) => {
            let said = it["args"].as_array()?.iter();
            let said = said.filter_map(|it| it["value"].as_str().or(it["description"].as_str()));
            Some(said.collect::<Vec<_>>().join(" "))
        }
        "Log.entryAdded" if it["entry"]["level"] == "error" => {
            let entry = &it["entry"];
            let of = entry["url"].as_str().filter(|it| !it.is_empty() && !it.starts_with("data:"));
            let text = entry["text"].as_str()?;
            Some(of.map_or_else(|| text.to_owned(), |of| format!("{text} ({of})")))
        }
        _ => None,
    }
}
