//! The icon of a page. Chromium loads it as the page would and draws it, so that nothing from the web is read here.
//! After T3 Code, see THIRD_PARTY_NOTICES.md.

use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use crucible_proto::{Blob, BrowserIcon, Failure};
use serde_json::{Value, json};

use super::agents::attach;
use super::page::Reach;
use super::{CLOSET, text};

/// Draws a picture as a PNG of 32 by 32.
const DRAW: &str = include_str!("icon.js");
/// What the page names as its icons, and where one is if it names none.
const NAMED: &str =
    "JSON.stringify([...document.querySelectorAll('link[rel~=\"icon\" i]')].map(it => it.href)
    .concat(/^https?:$/.test(location.protocol) ? location.origin + '/favicon.ico' : []).slice(0, 8))";

const PATIENCE: Duration = Duration::from_secs(5);
/// Longer ones are no icons.
const MOST: usize = 100_000;
const LONGEST: usize = 2048;

/// The first one that can be drawn. `tab` is also the name of its frame.
pub(super) async fn of(reach: &Reach, tab: &str) -> Option<BrowserIcon> {
    tokio::time::timeout(PATIENCE, look(reach, tab)).await.ok()?
}

async fn look(reach: &Reach, tab: &str) -> Option<BrowserIcon> {
    let world = json!({ "frameId": tab, "worldName": "crucible-icon" });
    let world = reach.call("Page.createIsolatedWorld", world).await.ok()?;
    let context = &world["executionContextId"];
    let ask = |script: String| run(reach, Some(context), script);
    let page = ask("location.href".to_owned()).await?;
    let named: Vec<String> = serde_json::from_str(&ask(NAMED.to_owned()).await?).ok()?;
    for address in named {
        let data = address.starts_with("data:image/") && address.len() <= MOST * 4 / 3;
        let web = ["http://", "https://"].iter().any(|it| address.starts_with(it));
        if !data && !(web && address.len() <= LONGEST) {
            continue;
        }
        let near = if data { Ok(Some(Default::default())) } else { load(reach, tab, &address).await };
        let mut drawn = String::new();
        if let Ok(loaded) = &near {
            let Some(loaded) = loaded else { continue };
            drawn = ask(draw(&address, loaded)).await.unwrap_or_default();
        }
        if drawn.is_empty() {
            // Spawned, as its page has to go also where nobody waits any more.
            let apart = tokio::spawn(apart(reach.clone(), address, near.ok().flatten()));
            drawn = apart.await.ok().flatten().unwrap_or_default();
        }
        if let Ok(picture) = STANDARD.decode(drawn)
            && !picture.is_empty()
        {
            return Some(BrowserIcon { page, picture: Blob(picture) });
        }
    }
    None
}

/// What kind of file it is and what is in it, as Base64.
type Loaded = (String, String);

fn draw(address: &str, (kind, data): &Loaded) -> String {
    let given = [address, kind, data].map(|it| Value::from(it).to_string()).join(", ");
    format!("{DRAW}({given}).catch(() => '')")
}

async fn run(reach: &Reach, context: Option<&Value>, script: String) -> Option<String> {
    let mut asked = json!({ "expression": script, "returnByValue": true, "awaitPromise": true });
    if let Some(context) = context {
        asked["contextId"] = context.clone();
    }
    Some(text(&reach.call("Runtime.evaluate", asked).await.ok()?["result"]["value"]))
}

/// Loads and draws it in an empty page, as many sites forbid theirs what they did not mean to be in it.
async fn apart(reach: Reach, address: String, loaded: Option<Loaded>) -> Option<String> {
    let page = json!({ "url": format!("{CLOSET}icon"), "background": true });
    let made = reach.browser.call(None, "Target.createTarget", page).await.ok()?;
    let target = text(&made["targetId"]);
    let drawn = async {
        let session = attach(&reach.browser, &target).await.ok()?;
        let closet = Reach { browser: reach.browser.clone(), session };
        let loaded = match loaded {
            Some(loaded) => loaded,
            None => load(&closet, &target, &address).await.ok()??,
        };
        run(&closet, None, draw(&address, &loaded)).await
    };
    // The page goes even where drawing never ends.
    let drawn = tokio::time::timeout(PATIENCE / 2, drawn).await.ok().flatten();
    let _ = reach.browser.call(None, "Target.closeTarget", json!({ "targetId": target })).await;
    drawn
}

/// Nothing if there is no such file or it is too long, and an error if the page may not have it.
async fn load(reach: &Reach, tab: &str, address: &str) -> Result<Option<Loaded>, Failure> {
    let options = json!({ "disableCache": false, "includeCredentials": true });
    let asked = json!({ "frameId": tab, "url": address, "options": options });
    let answer = reach.call("Network.loadNetworkResource", asked).await?;
    let loaded = &answer["resource"];
    let Some(handle) = loaded["stream"].as_str() else { return Ok(None) };
    let good = loaded["success"] == true && loaded["httpStatusCode"].as_f64().is_none_or(|it| it < 400.0);
    let mut all = Vec::new();
    let mut whole = false;
    while good && !whole && all.len() <= MOST {
        let Ok(part) = reach.call("IO.read", json!({ "handle": handle, "size": MOST + 1 })).await else {
            break;
        };
        let data = part["data"].as_str().unwrap_or_default();
        match part["base64Encoded"] == true {
            true => all.extend(STANDARD.decode(data).unwrap_or_default()),
            false => all.extend(data.as_bytes()),
        }
        whole = part["eof"] == true;
    }
    let _ = reach.call("IO.close", json!({ "handle": handle })).await;
    let named = loaded["headers"].as_object().into_iter().flatten();
    let kind = named.into_iter().find(|(name, _)| name.eq_ignore_ascii_case("content-type"));
    let kind = kind.and_then(|(_, it)| it.as_str()?.split(';').next()).unwrap_or_default().trim().to_owned();
    // Servers send this for files they do not know.
    let kind = if kind.starts_with("image/") { kind } else { String::new() };
    Ok((whole && !all.is_empty() && all.len() <= MOST).then(|| (kind, STANDARD.encode(all))))
}
