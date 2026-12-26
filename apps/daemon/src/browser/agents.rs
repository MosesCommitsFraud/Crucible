//! What agents do in the browser of their project: the same browser the user sees beside the chat, so every
//! step shows there. The tools are off until the user switches them on.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crucible_browser::Event;
use crucible_proto::{
    BrowserAct, BrowserPointer, BrowserSeen, BrowserTab, BrowserWish, Failure, FailureKind,
};
use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedReceiver;

use super::page::{Reach, Told};
use super::record::Recording;
use super::stays::{Dialog, Dialogs, stay};
use super::tools::{
    ACT, CLICK, CLOSE, CONSOLE, DIALOG, FILM, FILMED, GO, OPEN, READ, SCRIPT, SHOT, TABS, TYPE, VIEW, WAIT,
};
use super::{Browsers, Place, address, failed, is_bad, tabs};

/// At most so many lines of a console are told, the newest.
const MOST_SAID: usize = 100;

/// How long an agent waits while the user controls the browser.
const HOLD: Duration = Duration::from_secs(60);
/// How long a page may take to load, and the longest wait an agent may ask for.
const LOADING: Duration = Duration::from_secs(15);
const LONGEST: u64 = 30;
/// How much of a page's text `browser_read` gives.
const MOST_TEXT: usize = 6000;

/// A new tab first shows an empty page, which is not the one that was asked for.
const EMPTY: &str = "location.href === 'about:blank' && performance.now() < 3000";

/// Numbers what can be pressed or written into, and tells the page in lines.
const OUTLINE: &str = r#"(() => {
  document.querySelectorAll('[data-crucible]').forEach(it => it.removeAttribute('data-crucible'));
  const found = document.querySelectorAll('a[href],button,input,textarea,select,summary,[role=button],[role=link],[role=checkbox],[role=tab],[role=menuitem],[contenteditable=""],[contenteditable=true],[onclick]');
  const lines = [];
  let number = 0;
  for (const it of found) {
    const place = it.getBoundingClientRect();
    const look = getComputedStyle(it);
    if (place.width === 0 || place.height === 0 || look.visibility === 'hidden' || look.display === 'none') continue;
    number += 1;
    it.setAttribute('data-crucible', number);
    const tag = it.tagName.toLowerCase();
    const kind = it.getAttribute('role') || (tag === 'input' ? 'input ' + (it.type || 'text') : tag);
    const name = (it.getAttribute('aria-label') || it.innerText || it.value || it.placeholder || it.title || it.getAttribute('href') || '')
      .trim().replace(/\s+/g, ' ').slice(0, 80);
    lines.push('[' + number + '] ' + kind + (name ? ' "' + name + '"' : ''));
  }
  const text = (document.body ? document.body.innerText : '').replace(/\n{3,}/g, '\n\n');
  return JSON.stringify({ title: document.title, url: location.href, text, elements: lines });
})()"#;

pub(super) fn text<'a>(arguments: &'a Value, key: &str) -> Option<&'a str> {
    arguments.get(key).and_then(Value::as_str)
}

pub(super) fn invalid(said: &str) -> Failure {
    Failure::new(FailureKind::Invalid, said)
}

/// A tab an agent works in.
pub(super) struct Tab {
    pub(super) reach: Reach,
    pub(super) id: String,
    pub(super) told: tokio::sync::broadcast::Sender<Told>,
    pub(super) dialogs: Dialogs,
}

impl Tab {
    /// Fails once a dialog opens: Chromium only answers after that is closed.
    pub(super) async fn call(&self, method: &str, params: Value) -> Result<Value, Failure> {
        self.unless_asked(self.reach.call(method, params)).await
    }

    pub(super) async fn unless_asked<T>(
        &self,
        work: impl Future<Output = Result<T, Failure>>,
    ) -> Result<T, Failure> {
        tokio::select! {
            done = work => done,
            () = self.dialogs.opened(&self.id) => {
                Err(Failure::new(FailureKind::Conflict, "a dialog of the page is open"))
            }
        }
    }

    /// The value of a script, as JSON; a thrown error is the failure.
    pub(super) async fn run(&self, script: &str) -> Result<Value, Failure> {
        let ran = json!({ "expression": script, "returnByValue": true, "awaitPromise": true });
        let ran = self.call("Runtime.evaluate", ran).await?;
        if let Some(thrown) = ran.get("exceptionDetails") {
            let said = thrown["exception"]["description"].as_str().or(thrown["text"].as_str());
            return Err(Failure::new(FailureKind::Conflict, said.unwrap_or("the script failed").to_owned()));
        }
        Ok(ran["result"]["value"].clone())
    }

    /// Waits until the page has loaded and, if given, shows `wanted`.
    pub(super) async fn wait(&self, wanted: Option<&str>, longest: Duration) -> Result<bool, Failure> {
        let wanted = serde_json::to_string(wanted.unwrap_or_default()).unwrap_or_default();
        let check = format!(
            "document.readyState === 'complete' && !({EMPTY}) && (document.body ? document.body.innerText : '').includes({wanted})"
        );
        let until = tokio::time::Instant::now() + longest;
        loop {
            if self.dialogs.of(&self.id).is_some() {
                return Ok(false);
            }
            // A page that is just being replaced cannot answer.
            if self.run(&check).await.ok() == Some(Value::Bool(true)) {
                return Ok(true);
            }
            if tokio::time::Instant::now() >= until {
                return Ok(false);
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    }

    async fn state(&self) -> String {
        let said = self.run("JSON.stringify([document.title, location.href])").await.unwrap_or_default();
        let [title, url]: [String; 2] =
            said.as_str().and_then(|it| serde_json::from_str(it).ok()).unwrap_or_default();
        format!("Tab {}: \"{title}\" at {url}", self.id)
    }

    /// Shows whoever watches where the agent points.
    pub(super) fn point(&self, (x, y): (f64, f64), click: bool) {
        let at = BrowserPointer { x: x as f32, y: y as f32, click };
        let _ = self.told.send(Told { tab: self.id.clone(), seen: BrowserSeen::Agent(at) });
    }

    async fn press(&self, x: f64, y: f64) -> Result<(), Failure> {
        for kind in ["mouseMoved", "mousePressed", "mouseReleased"] {
            if kind != "mouseReleased" {
                self.point((x, y), kind == "mousePressed");
            }
            let pointer = json!({ "type": kind, "x": x, "y": y, "button": "left", "clickCount": 1 });
            self.call("Input.dispatchMouseEvent", pointer).await?;
        }
        Ok(())
    }

    /// The element `number` from the last `browser_read`, as Chromium refers to it.
    pub(super) async fn object(&self, number: u64) -> Result<Value, Failure> {
        let find = json!({ "expression": format!("document.querySelector('[data-crucible=\"{number}\"]')") });
        let found = self.call("Runtime.evaluate", find).await?;
        let object = found["result"]["objectId"].clone();
        if object.is_null() {
            return Err(invalid("there is no such element: read the page again"));
        }
        Ok(object)
    }

    /// What `function` gives, run on that element.
    pub(super) async fn on(&self, number: u64, function: &str, arguments: Value) -> Result<Value, Failure> {
        let object = self.object(number).await?;
        let ran = json!({
            "objectId": object, "functionDeclaration": function, "arguments": arguments,
            "returnByValue": true, "userGesture": true,
        });
        Ok(self.call("Runtime.callFunctionOn", ran).await?["result"]["value"].clone())
    }

    /// The middle of that element, where it is now.
    pub(super) async fn seen(&self, number: u64) -> Result<(f64, f64), Failure> {
        const MIDDLE: &str = "function () {
            const place = this.getBoundingClientRect();
            return [place.x + place.width / 2, place.y + place.height / 2];
        }";
        let place = self.on(number, MIDDLE, json!([])).await?;
        let place = place[0].as_f64().zip(place[1].as_f64());
        place.ok_or_else(|| invalid("there is no such element: read the page again"))
    }

    /// The same, once it is scrolled to where it can be seen.
    pub(super) async fn place(&self, number: u64) -> Result<(f64, f64), Failure> {
        const SHOW: &str =
            "function () { this.scrollIntoView({ block: 'center', inline: 'center', behavior: 'instant' }) }";
        self.on(number, SHOW, json!([])).await?;
        self.seen(number).await
    }

    async fn click(&self, number: u64) -> Result<(), Failure> {
        let (x, y) = self.place(number).await?;
        self.press(x, y).await
    }

    /// What the page wrote to its console so far, with its level. Chromium tells what it kept to whoever comes
    /// anew, so this does.
    async fn console(&self) -> Result<Vec<(String, String)>, Failure> {
        let (anew, mut heard) = self.apart().await?;
        let mut said = Vec::new();
        for method in ["Runtime.enable", "Log.enable"] {
            anew.call(method, json!({})).await?;
        }
        // What was kept comes at once; then it is quiet, unless the page never is.
        let end = Instant::now() + Duration::from_secs(3);
        while Instant::now() < end
            && let Ok(Some(event)) = tokio::time::timeout(Duration::from_millis(300), heard.recv()).await
        {
            said.extend(super::said(&event));
        }
        self.leave(anew).await;
        Ok(said)
    }

    /// Another way to the same tab, for one thing, and what Chromium tells there.
    pub(super) async fn apart(&self) -> Result<(Reach, UnboundedReceiver<Event>), Failure> {
        let browser = self.reach.browser.clone();
        let session = attach(&browser, &self.id).await?;
        let heard = browser.listen(&session);
        Ok((Reach { browser, session }, heard))
    }

    pub(super) async fn leave(&self, apart: Reach) {
        let detached = json!({ "sessionId": apart.session });
        let _ = apart.browser.call(None, "Target.detachFromTarget", detached).await;
        apart.browser.forget(&apart.session);
    }
}

impl Tab {
    async fn answer(&self, arguments: &Value) -> Result<String, Failure> {
        let dialog = self.dialogs.of(&self.id).ok_or_else(|| invalid("no dialog is open there"))?;
        let accept = arguments["accept"].as_bool().ok_or_else(|| invalid("give accept"))?;
        dialog.answer(accept, text(arguments, "text").unwrap_or_default()).await?;
        self.dialogs.over(&self.id);
        self.wait(None, Duration::from_secs(5)).await?;
        let state = if self.dialogs.of(&self.id).is_none() { self.state().await } else { String::new() };
        self.with_dialog(Ok(format!("Answered. {state}")))
    }

    /// Says so if a dialog opened with what was done. Whatever failed then only failed because of it.
    fn with_dialog(&self, done: Result<String, Failure>) -> Result<String, Failure> {
        match self.dialogs.of(&self.id).as_ref().map(Dialog::told) {
            Some(asks) => Ok(format!(
                "{} The page now shows a dialog and waits: {asks}. Answer it with browser_dialog.",
                done.unwrap_or_else(|_| "Done.".into())
            )),
            None => done,
        }
    }
}

pub(super) async fn attach(browser: &crucible_browser::Browser, tab: &str) -> Result<String, Failure> {
    let attached = json!({ "targetId": tab, "flatten": true });
    let attached = browser.call(None, "Target.attachToTarget", attached).await.map_err(failed)?;
    Ok(attached["sessionId"].as_str().ok_or_else(|| failed("no session for the tab"))?.to_owned())
}

/// Where something that an agent made of `tab` goes.
pub(super) fn new_file(folder: &Path, tab: &str, kind: &str) -> Result<PathBuf, Failure> {
    std::fs::create_dir_all(folder).map_err(failed)?;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    Ok(folder.join(format!("{tab}-{}.{kind}", stamp.as_millis())))
}

impl Browsers {
    /// The tab an agent named, else the one it used last, else the newest.
    async fn tab(&self, place: Place, named: Option<&str>) -> Result<Tab, Failure> {
        let browser = self.of(place).await?;
        let all = tabs(&browser).await?;
        let last = self.used.lock().await.get(&place).cloned();
        let id = match named {
            Some(named) => all.iter().find(|it| it.id == named).map(|it| it.id.clone()),
            None => last
                .filter(|last| all.iter().any(|it| it.id == *last))
                .or_else(|| all.last().map(|it| it.id.clone())),
        };
        let id = id.ok_or_else(|| invalid("there is no such tab: open one with browser_open"))?;
        let reach = self.reach(&browser, &id, &all).await?;
        self.used.lock().await.insert(place, id.clone());
        Ok(Tab { reach, id, told: self.told.clone(), dialogs: self.dialogs.clone() })
    }

    /// The way to `tab`, the same each time.
    pub(super) async fn reach(
        &self,
        browser: &Arc<crucible_browser::Browser>,
        tab: &str,
        all: &[BrowserTab],
    ) -> Result<Reach, Failure> {
        let mut stays = self.stays.lock().await;
        stays.retain(|id, it| {
            let here = Arc::ptr_eq(&it.browser, browser);
            let there = !it.browser.is_gone() && (!here || all.iter().any(|tab| tab.id == *id));
            if !there {
                it.browser.forget(&it.session);
            }
            there
        });
        if let Some(reach) = stays.get(tab) {
            return Ok(reach.clone());
        }
        let session = attach(browser, tab).await?;
        let reach = Reach { browser: browser.clone(), session };
        let heard = browser.listen(&reach.session);
        reach.call("Page.enable", json!({})).await?;
        tokio::spawn(stay(tab.to_owned(), reach.clone(), self.dialogs.clone(), heard));
        stays.insert(tab.to_owned(), reach.clone());
        Ok(reach)
    }

    fn is_held(&self, place: Place) -> bool {
        self.held.lock().unwrap_or_else(std::sync::PoisonError::into_inner).contains(&place)
    }

    /// One of the browser tools of an agent of `project`. Waits while the user controls the browser.
    pub async fn tool(&self, place: Place, name: &str, arguments: &Value) -> Result<String, Failure> {
        let until = tokio::time::Instant::now() + HOLD;
        while self.is_held(place) {
            if tokio::time::Instant::now() >= until {
                let said = "the user controls the browser now. Do something else, or try again later.";
                return Err(Failure::new(FailureKind::Conflict, said));
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        let named = text(arguments, "tab");
        if name == OPEN {
            let url = text(arguments, "url").map(str::trim).filter(|it| !it.is_empty());
            let url = address(url.ok_or_else(|| invalid("give the address"))?);
            let browser = self.of(place).await?;
            let made =
                browser.call(None, "Target.createTarget", json!({ "url": url })).await.map_err(failed)?;
            let id = made["targetId"].as_str().ok_or_else(|| failed("no tab"))?.to_owned();
            let tab = self.tab(place, Some(&id)).await?;
            let done = async {
                let loaded = tab.wait(None, LOADING).await?;
                let note = if loaded { "" } else { " It has not finished loading yet." };
                Ok(format!("{}.{note} Read it with browser_read.", tab.state().await))
            };
            return tab.with_dialog(done.await);
        }
        if name == TABS {
            let browser = self.of(place).await?;
            let all = tabs(&browser).await?;
            let lines = all.iter().map(|it| format!("{}: \"{}\" at {}", it.id, it.title, it.url));
            return Ok(lines.collect::<Vec<_>>().join("\n"));
        }
        if name == FILMED {
            return self.filmed(place, named).await;
        }
        let tab = self.tab(place, named).await?;
        match name {
            CLOSE => {
                self.act(place, BrowserAct::Close { tab: tab.id }).await?;
                return Ok("Closed.".into());
            }
            DIALOG => return tab.answer(arguments).await,
            VIEW => {
                let wish = super::acts::wish(arguments)?;
                self.wish(&tab, wish).await?;
                return Ok(format!("Done. {}.", tab.state().await));
            }
            _ => {}
        }
        if let Some(dialog) = tab.dialogs.of(&tab.id) {
            let said = format!("the page stands still until browser_dialog answers it: {}", dialog.told());
            return Err(Failure::new(FailureKind::Conflict, said));
        }
        let done = match name {
            FILM => match self.film(place, &tab, false).await {
                Ok(()) => Ok(format!("Recording {}. End it with {FILMED}.", tab.state().await)),
                Err(failure) => Err(failure),
            },
            _ => self.use_tab(&tab, name, arguments).await,
        };
        tab.with_dialog(done)
    }

    /// The window shows it if one watches the tab. Else it is done here, and told to the next one.
    async fn wish(&self, tab: &Tab, wish: BrowserWish) -> Result<(), Failure> {
        if self.is_seen(&tab.id) {
            let _ = tab.told.send(Told { tab: tab.id.clone(), seen: BrowserSeen::Wish(wish) });
            // Until the window has asked for that size.
            tokio::time::sleep(Duration::from_millis(500)).await;
            return Ok(());
        }
        tab.look(&wish).await?;
        let mut wishes = self.wishes.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        wishes.entry(tab.id.clone()).or_default().add(wish);
        Ok(())
    }

    pub(super) async fn film(&self, place: Place, tab: &Tab, by_user: bool) -> Result<(), Failure> {
        let mut films = self.films.lock().await;
        films.retain(|it| !it.is_over());
        if films.iter().any(|it| it.tab == tab.id) {
            return Err(Failure::new(FailureKind::Conflict, "this tab is being recorded already"));
        }
        let videos = *self.videos.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut film = tab.record(place, videos).await?;
        film.by_user = by_user;
        films.push(film);
        Ok(())
    }

    /// Also of a tab that is closed by now.
    async fn filmed(&self, place: Place, named: Option<&str>) -> Result<String, Failure> {
        let last = self.used.lock().await.get(&place).cloned();
        let film = {
            let mut films = self.films.lock().await;
            let mine = |it: &Recording| it.place == place && !it.by_user;
            let mine: Vec<_> = (0..films.len()).filter(|at| mine(&films[*at])).collect();
            let of = |tab: &str| mine.iter().find(|at| films[**at].tab == tab).copied();
            let found = match named {
                Some(named) => of(named),
                None => last.and_then(|it| of(&it)).or(if let [only] = mine[..] { Some(only) } else { None }),
            };
            films.remove(found.ok_or_else(|| invalid("nothing is being recorded there"))?)
        };
        let tab = self.tab(place, Some(&film.tab.clone())).await.ok();
        let (path, cut) = film.stop(tab.as_ref(), &self.shots).await?;
        let cut = if cut { " It ends early, as it got too large." } else { "" };
        Ok(format!("The recording is in {}.{cut}", path.display()))
    }

    async fn use_tab(&self, tab: &Tab, name: &str, arguments: &Value) -> Result<String, Failure> {
        match name {
            GO => {
                tab.go(arguments).await?;
                let loaded = tab.wait(None, LOADING).await?;
                let note = if loaded { "" } else { " It has not finished loading yet." };
                Ok(format!("{}.{note}", tab.state().await))
            }
            ACT => {
                let done = tab.act(arguments).await?;
                Ok(format!("{done}. {}.", tab.state().await))
            }
            READ => {
                let read = tab.run(OUTLINE).await?;
                let read: Value =
                    read.as_str().and_then(|it| serde_json::from_str(it).ok()).unwrap_or_default();
                let mut page = read["text"].as_str().unwrap_or_default().to_owned();
                if page.len() > MOST_TEXT {
                    let cut = (0..=MOST_TEXT).rev().find(|it| page.is_char_boundary(*it)).unwrap_or_default();
                    page.truncate(cut);
                    page.push_str("\n…");
                }
                let elements = read["elements"].as_array().cloned().unwrap_or_default();
                let elements = elements.iter().filter_map(Value::as_str).collect::<Vec<_>>().join("\n");
                Ok(format!(
                    "Tab {}: \"{}\" at {}\n\nText:\n{page}\n\nElements, by the number browser_click and browser_type take:\n{elements}",
                    tab.id,
                    read["title"].as_str().unwrap_or_default(),
                    read["url"].as_str().unwrap_or_default(),
                ))
            }
            CLICK => {
                let number = arguments.get("element").and_then(Value::as_u64);
                tab.click(number.ok_or_else(|| invalid("give the element's number from browser_read"))?)
                    .await?;
                tab.wait(None, Duration::from_secs(5)).await?;
                Ok(format!("Clicked. {}.", tab.state().await))
            }
            TYPE => {
                let written = text(arguments, "text").ok_or_else(|| invalid("give the text"))?;
                if let Some(number) = arguments.get("element").and_then(Value::as_u64) {
                    tab.click(number).await?;
                }
                tab.call("Input.insertText", json!({ "text": written })).await?;
                if arguments.get("enter").and_then(Value::as_bool) == Some(true) {
                    let key = |kind: &str| json!({ "type": kind, "key": "Enter", "code": "Enter", "windowsVirtualKeyCode": 13, "text": "\r" });
                    tab.call("Input.dispatchKeyEvent", key("keyDown")).await?;
                    tab.call("Input.dispatchKeyEvent", key("keyUp")).await?;
                    tab.wait(None, Duration::from_secs(5)).await?;
                }
                Ok(format!("Typed. {}.", tab.state().await))
            }
            WAIT => {
                let seconds =
                    arguments.get("seconds").and_then(Value::as_u64).unwrap_or(10).clamp(1, LONGEST);
                let wanted = text(arguments, "text");
                let found = tab.wait(wanted, Duration::from_secs(seconds)).await?;
                let what = |loaded: &str| wanted.map_or(loaded.to_owned(), |it| format!("\"{it}\" shows"));
                Ok(if found {
                    format!("{}. {}.", what("The page has loaded"), tab.state().await)
                } else {
                    format!("Not after {seconds} s: {}. {}.", what("the page has loaded"), tab.state().await)
                })
            }
            SCRIPT => {
                let script = text(arguments, "script").ok_or_else(|| invalid("give the script"))?;
                let value = tab.run(script).await?;
                Ok(serde_json::to_string_pretty(&value).unwrap_or_default())
            }
            CONSOLE => {
                let errors = arguments["errors"].as_bool().unwrap_or(false);
                let said = tab.console().await?;
                let said: Vec<_> = said.into_iter().filter(|(level, _)| !errors || is_bad(level)).collect();
                let lines: Vec<_> = said
                    .iter()
                    .skip(said.len().saturating_sub(MOST_SAID))
                    .map(|(level, text)| format!("[{level}] {text}"))
                    .collect();
                let lines =
                    if lines.is_empty() { "Nothing was written.".to_owned() } else { lines.join("\n") };
                Ok(format!("{}\n{lines}", tab.state().await))
            }
            SHOT => {
                let png = tab.reach.browser.picture(&tab.reach.session).await.map_err(failed)?;
                let path = new_file(&self.shots, &tab.id, "png")?;
                std::fs::write(&path, png).map_err(failed)?;
                Ok(format!(
                    "The picture of {} is in {}. Look at it with your tool for images.",
                    tab.state().await,
                    path.display()
                ))
            }
            _ => Err(invalid("no such tool")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Needs a Chromium: `cargo test -p crucibled agents -- --ignored`.
    #[tokio::test]
    #[ignore = "starts a Chromium"]
    async fn an_agent_reads_clicks_types_and_looks() {
        let folder = tempfile::tempdir().unwrap();
        let browsers = Browsers::new(folder.path().join("browser"), folder.path().join("pictures"));
        let page = "data:text/html,<title>Form</title><p>Hello there</p>\
                    <input placeholder='Name'><button onclick=\"document.title='Sent '+document.querySelector('input').value\">Send</button>";
        let use_ =
            async |name: &str, arguments: Value| browsers.tool(Place::Project(None), name, &arguments).await;
        let opened = use_(OPEN, json!({ "url": page })).await.unwrap();
        assert!(opened.contains("\"Form\""), "{opened}");
        let read = use_(READ, json!({})).await.unwrap();
        assert!(read.contains("Hello there"), "{read}");
        assert!(read.contains("[1] input text \"Name\"") && read.contains("[2] button \"Send\""), "{read}");
        let typed = use_(TYPE, json!({ "element": 1, "text": "Ada" })).await.unwrap();
        assert!(typed.starts_with("Typed."), "{typed}");
        let clicked = use_(CLICK, json!({ "element": 2 })).await.unwrap();
        assert!(clicked.contains("\"Sent Ada\""), "{clicked}");
        let waited = use_(WAIT, json!({ "text": "Hello", "seconds": 2 })).await.unwrap();
        assert!(waited.starts_with("\"Hello\" shows"), "{waited}");
        let missing = use_(WAIT, json!({ "text": "Goodbye", "seconds": 1 })).await.unwrap();
        assert!(missing.starts_with("Not after 1 s"), "{missing}");
        let value = use_(SCRIPT, json!({ "script": "Promise.resolve(6 * 7)" })).await.unwrap();
        assert_eq!(value, "42");
        let thrown = use_(SCRIPT, json!({ "script": "nothing.here" })).await.unwrap_err();
        assert!(thrown.message.contains("nothing"), "{}", thrown.message);
        let shot = use_(SHOT, json!({})).await.unwrap();
        let path = shot.split(" is in ").nth(1).and_then(|it| it.split(". Look").next()).unwrap();
        assert!(std::fs::read(path).unwrap().starts_with(b"\x89PNG"));
        assert!(use_(CLICK, json!({ "element": 9 })).await.is_err());
        let tabs = use_(TABS, json!({})).await.unwrap();
        assert!(tabs.contains("\"Sent Ada\""), "{tabs}");
        // A thread of its own gets another browser, with nothing of the project's and no profile kept.
        let own = Place::Own(crucible_proto::ThreadId::new());
        let mine = browsers.tool(own, TABS, &json!({})).await.unwrap();
        assert!(!mine.contains("Sent Ada"), "{mine}");
        let mut kept: Vec<_> = std::fs::read_dir(folder.path().join("browser"))
            .unwrap()
            .flatten()
            .map(|it| it.file_name())
            .collect();
        kept.sort();
        assert_eq!(kept, ["downloads", "none"]);
        // What the page wrote before anyone asked, and only the bad part when asked for that.
        let noisy = "data:text/html,<title>Noisy</title><script>console.log('starting', 3); \
                     console.warn('slow'); setTimeout(() => { throw new Error('broken') })</script>";
        use_(OPEN, json!({ "url": noisy })).await.unwrap();
        tokio::time::sleep(Duration::from_millis(300)).await;
        let said = use_(CONSOLE, json!({})).await.unwrap();
        // Chromium keeps warnings and errors from before, but not always plain logs.
        assert!(said.contains("[warning] slow"), "{said}");
        assert!(said.contains("[error] Error: broken"), "{said}");
        let bad = use_(CONSOLE, json!({ "errors": true })).await.unwrap();
        assert!(bad.contains("slow") && bad.contains("broken"), "{bad}");
        use_(SCRIPT, json!({ "script": "console.info('now')" })).await.unwrap();
        let bad = use_(CONSOLE, json!({ "errors": true })).await.unwrap();
        assert!(!bad.contains("now"), "{bad}");
        // While the user holds the browser, the agent waits.
        browsers.act(Place::Project(None), crucible_proto::BrowserAct::Hold { held: true }).await.unwrap();
        let giving = browsers.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(600)).await;
            giving.act(Place::Project(None), crucible_proto::BrowserAct::Hold { held: false }).await.unwrap();
        });
        let asked = tokio::time::Instant::now();
        use_(TABS, json!({})).await.unwrap();
        assert!(asked.elapsed() >= Duration::from_millis(500));
    }

    /// Needs a Chromium, as the one above.
    #[tokio::test]
    #[ignore = "starts a Chromium"]
    async fn an_agent_answers_dialogs_and_does_what_a_hand_does() {
        let folder = tempfile::tempdir().unwrap();
        let browsers = Browsers::new(folder.path().join("browser"), folder.path().join("pictures"));
        let use_ =
            async |name: &str, arguments: Value| browsers.tool(Place::Project(None), name, &arguments).await;
        let act = async |arguments: Value| use_(ACT, arguments).await;
        let title = async || use_(SCRIPT, json!({ "script": "document.title" })).await.unwrap();
        // A dialog does not hold the agent, and nothing else goes on before its answer.
        let asks = "data:text/html,<title>Asks</title><button onclick=\"document.title = prompt('Name?', 'Ada')\">Ask</button>";
        use_(OPEN, json!({ "url": asks })).await.unwrap();
        use_(READ, json!({})).await.unwrap();
        let begun = tokio::time::Instant::now();
        let clicked = use_(CLICK, json!({ "element": 1 })).await.unwrap();
        assert!(clicked.contains("(prompt) \"Name?\", filled in: \"Ada\""), "{clicked}");
        assert!(begun.elapsed() < Duration::from_secs(5));
        let read = use_(READ, json!({})).await.unwrap_err();
        assert!(read.message.contains("stands still"), "{}", read.message);
        let answered = use_(DIALOG, json!({ "accept": true, "text": "Grace" })).await.unwrap();
        assert!(answered.contains("\"Grace\""), "{answered}");
        assert!(use_(DIALOG, json!({ "accept": true })).await.is_err());
        // Somewhere else, back, and there again.
        let page = "data:text/html,<title>Page</title><body style='margin:0;height:4000px'>\
                    <select onchange=\"document.title=value\"><option>One<option value=2>Two</select>\
                    <input onkeydown=\"document.title=event.code\"><button onmouseover=\"document.title='Over'\">Here</button>\
                    <input type=file onchange=\"document.title=files[0].name\">";
        let went = use_(GO, json!({ "url": page })).await.unwrap();
        assert!(went.contains("\"Page\""), "{went}");
        let back = use_(GO, json!({ "to": "back" })).await.unwrap();
        assert!(back.contains("\"Asks\""), "{back}");
        use_(GO, json!({ "to": "forward" })).await.unwrap();
        assert!(use_(GO, json!({ "to": "forward" })).await.is_err());
        use_(READ, json!({})).await.unwrap();
        assert!(
            act(json!({ "do": "select", "element": 1, "values": ["Two"] })).await.unwrap().contains("Two")
        );
        assert_eq!(title().await, "\"2\"");
        assert!(act(json!({ "do": "select", "element": 1, "values": ["Three"] })).await.is_err());
        use_(CLICK, json!({ "element": 2 })).await.unwrap();
        act(json!({ "do": "press", "key": "ArrowDown" })).await.unwrap();
        assert_eq!(title().await, "\"ArrowDown\"");
        act(json!({ "do": "hover", "element": 3 })).await.unwrap();
        assert_eq!(title().await, "\"Over\"");
        let file = folder.path().join("note.txt");
        std::fs::write(&file, "hello").unwrap();
        act(json!({ "do": "upload", "element": 4, "paths": [file] })).await.unwrap();
        assert_eq!(title().await, "\"note.txt\"");
        act(json!({ "do": "scroll", "down": 500 })).await.unwrap();
        let down = use_(SCRIPT, json!({ "script": "scrollY > 100" })).await.unwrap();
        assert_eq!(down, "true");
        // One thing onto another, as browsers do it themselves.
        let drags = "data:text/html,<title>Drags</title><p role=button draggable=true ondragstart=\"event.dataTransfer.setData('text','x')\">What</p>\
                     <p role=button style='margin-top:200px' ondragover=\"event.preventDefault()\" ondrop=\"event.preventDefault();document.title='Dropped'\">Where</p>";
        use_(GO, json!({ "url": drags })).await.unwrap();
        use_(READ, json!({})).await.unwrap();
        act(json!({ "do": "drag", "element": 1, "onto": 2 })).await.unwrap();
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(title().await, "\"Dropped\"");
        // Its size and colors stay until a window shows it, which then has them.
        use_(VIEW, json!({ "width": 390, "height": 700, "colors": "dark" })).await.unwrap();
        let look = "[innerWidth, innerHeight, matchMedia('(prefers-color-scheme: dark)').matches].join()";
        assert_eq!(use_(SCRIPT, json!({ "script": look })).await.unwrap(), "\"390,700,true\"");
        let tab = browsers.used.lock().await[&Place::Project(None)].clone();
        let (outgoing, mut sent) = tokio::sync::mpsc::channel(64);
        let (_input, taken) = tokio::sync::mpsc::unbounded_channel();
        let watched = super::super::Watched {
            tab: tab.clone(),
            channel: 1,
            width: 800,
            height: 600,
            scale: 1.0,
            answers: true,
        };
        browsers.watch(Place::Project(None), watched, taken, outgoing.downgrade()).await.unwrap();
        loop {
            let sent = tokio::time::timeout(Duration::from_secs(10), sent.recv()).await.unwrap().unwrap();
            let crate::connection::Out::Frame(frame) = sent else { continue };
            if let Some(BrowserSeen::Wish(wish)) = BrowserSeen::decode(&frame.payload) {
                assert_eq!(wish.size, Some((390, 700)));
                break;
            }
        }
        use_(CLOSE, json!({ "tab": tab })).await.unwrap();
        assert!(!use_(TABS, json!({})).await.unwrap().contains("Drags"));
    }

    /// How a page finds the colors of a video at its first and last picture, and whether that has a key in the middle
    /// below.
    fn colors(said: &str) -> String {
        let path = said.strip_prefix("The recording is in ").and_then(|it| it.strip_suffix('.')).unwrap();
        let video = std::fs::read(path).unwrap();
        format!(
            "(async () => {{
                const video = document.createElement('video');
                video.src = 'data:video/{};base64,{}';
                await new Promise((resolve, reject) => {{ video.onloadeddata = resolve; video.onerror = reject; }});
                const canvas = new OffscreenCanvas(video.videoWidth, video.videoHeight).getContext('2d');
                const color = async at => {{
                    await new Promise(resolve => {{ video.onseeked = resolve; video.currentTime = at; }});
                    canvas.drawImage(video, 0, 0);
                    const [red, green, blue] = canvas.getImageData(video.videoWidth - 20, 60, 1, 1).data;
                    return red > 200 && green > 170 && blue < 90 ? 'gold' : red < 60 && blue > 90 ? 'teal' : [red, green, blue].join();
                }};
                const colors = [await color(0.01), await color(1000)].join(' to ');
                const scale = video.videoWidth / innerWidth;
                const row = canvas.getImageData(video.videoWidth / 2 - 40 * scale, video.videoHeight - 51 * scale, 80 * scale, 1).data;
                return colors + (row.some((it, at) => at % 4 === 0 && it < 90) ? ' with a key' : '');
            }})()",
            if path.ends_with("mp4") { "mp4" } else { "webm" },
            base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &video),
        )
    }

    /// Needs a Chromium: `cargo test -p crucibled agents -- --ignored`.
    #[tokio::test]
    #[ignore = "starts a Chromium"]
    async fn an_agent_records_a_tab() {
        let folder = tempfile::tempdir().unwrap();
        let browsers = Browsers::new(folder.path().join("browser"), folder.path().join("pictures"));
        let use_ =
            async |name: &str, arguments: Value| browsers.tool(Place::Project(None), name, &arguments).await;
        let page = "data:text/html,<title>Moves</title><body style='background:teal'>\
                    <button onclick=\"document.body.style.background='gold'\">Go</button><input type=password>";
        use_(OPEN, json!({ "url": page })).await.unwrap();
        browsers.film_as(crucible_proto::Videos { keys: true, presses: true, smooth: true });
        assert!(use_(FILMED, json!({})).await.is_err());
        let before = use_(TABS, json!({})).await.unwrap();
        use_(FILM, json!({})).await.unwrap();
        assert!(use_(FILM, json!({})).await.is_err(), "one at a time");
        use_(READ, json!({})).await.unwrap();
        use_(CLICK, json!({ "element": 1 })).await.unwrap();
        tokio::time::sleep(Duration::from_millis(1500)).await;
        let press = json!({ "do": "press", "key": "K" });
        use_(ACT, press.clone()).await.unwrap();
        let tabs = use_(TABS, json!({})).await.unwrap();
        assert_eq!(tabs.lines().count(), before.lines().count(), "what makes the video is no tab: {tabs}");
        let look = colors(&use_(FILMED, json!({})).await.unwrap());
        assert_eq!(use_(SCRIPT, json!({ "script": look })).await.unwrap(), "\"teal to gold with a key\"");
        // Nobody sees what goes into a field for a password.
        use_(FILM, json!({})).await.unwrap();
        use_(CLICK, json!({ "element": 2 })).await.unwrap();
        use_(ACT, press).await.unwrap();
        let look = colors(&use_(FILMED, json!({})).await.unwrap());
        assert_eq!(use_(SCRIPT, json!({ "script": look })).await.unwrap(), "\"gold to gold\"");
        // Also of a tab that was closed meanwhile.
        use_(FILM, json!({})).await.unwrap();
        use_(OPEN, json!({ "url": "data:text/html,Other" })).await.unwrap();
        let tab = use_(TABS, json!({})).await.unwrap();
        let tab = tab.lines().find(|it| it.contains("Moves")).and_then(|it| it.split(':').next()).unwrap();
        use_(CLOSE, json!({ "tab": tab })).await.unwrap();
        assert!(use_(FILMED, json!({})).await.unwrap().starts_with("The recording is in "));
    }
}
