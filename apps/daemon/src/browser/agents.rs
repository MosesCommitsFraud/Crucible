//! What agents do in the browser of their project: the same browser the user sees beside the chat, so every
//! step shows there. The tools are off until the user switches them on.

use std::time::Duration;

use crucible_proto::{Failure, FailureKind, OwnTool, ProjectId};
use serde_json::{Value, json};

use super::{Browsers, address, failed, tabs};

pub const OPEN: &str = "browser_open";
pub const TABS: &str = "browser_tabs";
pub const READ: &str = "browser_read";
pub const CLICK: &str = "browser_click";
pub const TYPE: &str = "browser_type";
pub const WAIT: &str = "browser_wait";
pub const SCRIPT: &str = "browser_script";
pub const SHOT: &str = "browser_screenshot";
pub const CONSOLE: &str = "browser_console";

pub const ALL: [&str; 9] = [OPEN, TABS, READ, CLICK, TYPE, WAIT, SCRIPT, SHOT, CONSOLE];

/// At most so many lines of a console are told, the newest.
const MOST_SAID: usize = 100;

/// The tools, as the agent sees them.
pub fn tools() -> Vec<OwnTool> {
    let tab = json!({ "type": "string", "description": "The tab's id; the one used last if left out" });
    let tool = |name: &str, description: &str, properties: Value, required: &[&str]| OwnTool {
        name: name.into(),
        description: description.into(),
        schema: json!({ "type": "object", "properties": properties, "required": required }),
    };
    vec![
        tool(
            OPEN,
            "Open an address in a new tab of this project's browser, which runs on the computer this thread works \
             on, so localhost is yours. The user sees the tab beside the chat. Waits until it has loaded.",
            json!({ "url": { "type": "string", "description": "Such as localhost:3000 or https://example.com" } }),
            &["url"],
        ),
        tool(TABS, "List the tabs of this project's browser.", json!({}), &[]),
        tool(
            READ,
            "Read a tab: its title, address, text, and the elements that can be clicked or typed into, each \
             with a number. Read again after the page changed: the numbers are only good until then.",
            json!({ "tab": tab }),
            &[],
        ),
        tool(
            CLICK,
            "Click an element of a tab by its number from browser_read, as the user would with the mouse.",
            json!({ "element": { "type": "integer" }, "tab": tab }),
            &["element"],
        ),
        tool(
            TYPE,
            "Type text into a tab, into the element of that number from browser_read if given, else where the \
             keyboard is. With enter, press Enter after it.",
            json!({ "text": { "type": "string" }, "element": { "type": "integer" }, "enter": { "type": "boolean" }, "tab": tab }),
            &["text"],
        ),
        tool(
            WAIT,
            "Wait until a tab has loaded and, if given, shows the text. At most 30 seconds.",
            json!({ "text": { "type": "string" }, "seconds": { "type": "integer" }, "tab": tab }),
            &[],
        ),
        tool(
            SCRIPT,
            "Run JavaScript in a tab and get its value as JSON. A promise is waited for.",
            json!({ "script": { "type": "string" }, "tab": tab }),
            &["script"],
        ),
        tool(
            SHOT,
            "Take a picture of what a tab shows. Gives the path of a PNG file to look at.",
            json!({ "tab": tab }),
            &[],
        ),
        tool(
            CONSOLE,
            "What a tab's page wrote to its console since it loaded: warnings, errors, uncaught exceptions \
             and requests that failed. Plain logs only where the browser kept them.",
            json!({
                "errors": { "type": "boolean", "description": "Only warnings and errors" },
                "tab": tab,
            }),
            &[],
        ),
    ]
}

/// How long an agent waits while the user controls the browser.
const HOLD: Duration = Duration::from_secs(60);
/// How long a page may take to load, and the longest wait an agent may ask for.
const LOADING: Duration = Duration::from_secs(15);
const LONGEST: u64 = 30;
/// How much of a page's text `browser_read` gives.
const MOST_TEXT: usize = 6000;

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

fn text<'a>(arguments: &'a Value, key: &str) -> Option<&'a str> {
    arguments.get(key).and_then(Value::as_str)
}

fn invalid(said: &str) -> Failure {
    Failure::new(FailureKind::Invalid, said)
}

/// A tab an agent works in, attached for one call.
fn text_of(value: &Value) -> Option<String> {
    value.as_str().filter(|it| !it.is_empty()).map(str::to_owned)
}

/// A warning or an error, in the words of the console and of Chromium's log.
fn is_bad(level: &str) -> bool {
    matches!(level, "warning" | "warn" | "error" | "assert")
}

struct Tab {
    browser: std::sync::Arc<crucible_browser::Browser>,
    id: String,
    session: String,
}

impl Tab {
    async fn call(&self, method: &str, params: Value) -> Result<Value, Failure> {
        self.browser.call(Some(&self.session), method, params).await.map_err(failed)
    }

    /// The value of a script, as JSON; a thrown error is the failure.
    async fn run(&self, script: &str) -> Result<Value, Failure> {
        let ran = json!({ "expression": script, "returnByValue": true, "awaitPromise": true });
        let ran = self.call("Runtime.evaluate", ran).await?;
        if let Some(thrown) = ran.get("exceptionDetails") {
            let said = thrown["exception"]["description"].as_str().or(thrown["text"].as_str());
            return Err(Failure::new(FailureKind::Conflict, said.unwrap_or("the script failed").to_owned()));
        }
        Ok(ran["result"]["value"].clone())
    }

    /// Waits until the page has loaded and, if given, shows `wanted`.
    async fn wait(&self, wanted: Option<&str>, longest: Duration) -> Result<bool, Failure> {
        let wanted = serde_json::to_string(wanted.unwrap_or_default()).unwrap_or_default();
        let check = format!(
            "document.readyState === 'complete' && (document.body ? document.body.innerText : '').includes({wanted})"
        );
        let until = tokio::time::Instant::now() + longest;
        loop {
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

    async fn press(&self, x: f64, y: f64) -> Result<(), Failure> {
        for kind in ["mouseMoved", "mousePressed", "mouseReleased"] {
            let pointer = json!({ "type": kind, "x": x, "y": y, "button": "left", "clickCount": 1 });
            self.call("Input.dispatchMouseEvent", pointer).await?;
        }
        Ok(())
    }

    /// Presses the middle of element `number` from the last `browser_read`.
    async fn click(&self, number: u64) -> Result<(), Failure> {
        let script = format!(
            "(() => {{ const it = document.querySelector('[data-crucible=\"{number}\"]'); if (!it) return null; \
             it.scrollIntoView({{ block: 'center', inline: 'center' }}); const place = it.getBoundingClientRect(); \
             return [place.x + place.width / 2, place.y + place.height / 2]; }})()"
        );
        let place = self.run(&script).await?;
        let Some([x, y]) =
            place.as_array().and_then(|it| Some([it.first()?.as_f64()?, it.get(1)?.as_f64()?]))
        else {
            return Err(invalid("there is no such element: read the page again"));
        };
        self.press(x, y).await
    }

    /// What the page wrote to its console so far, with its level. Chromium tells what it kept once asked.
    async fn console(&self) -> Result<Vec<(String, String)>, Failure> {
        let mut heard = self.browser.listen(&self.session);
        self.call("Runtime.enable", json!({})).await?;
        self.call("Log.enable", json!({})).await?;
        let mut said = Vec::new();
        // What was kept comes at once; then it is quiet.
        while let Ok(Some(event)) = tokio::time::timeout(Duration::from_millis(300), heard.recv()).await {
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
                    said.push((text_of(&params["type"]).unwrap_or_default(), parts.join(" ")));
                }
                "Runtime.exceptionThrown" => {
                    let thrown = &params["exceptionDetails"];
                    let text =
                        text_of(&thrown["exception"]["description"]).or_else(|| text_of(&thrown["text"]));
                    said.push(("error".to_owned(), text.unwrap_or_default()));
                }
                "Log.entryAdded" => {
                    let entry = &params["entry"];
                    let mut text = text_of(&entry["text"]).unwrap_or_default();
                    if let Some(url) = text_of(&entry["url"]) {
                        text = format!("{text} ({url})");
                    }
                    said.push((text_of(&entry["level"]).unwrap_or_default(), text));
                }
                _ => {}
            }
        }
        let _ = self.call("Log.disable", json!({})).await;
        Ok(said)
    }

    async fn end(self) {
        let detach = json!({ "sessionId": self.session });
        let _ = self.browser.call(None, "Target.detachFromTarget", detach).await;
        self.browser.forget(&self.session);
    }
}

impl Browsers {
    /// The tab an agent named, else the one it used last, else the newest.
    async fn tab(&self, project: Option<ProjectId>, named: Option<&str>) -> Result<Tab, Failure> {
        let browser = self.of(project).await?;
        let all = tabs(&browser).await?;
        let last = self.used.lock().await.get(&project).cloned();
        let id = match named {
            Some(named) => all.iter().find(|it| it.id == named).map(|it| it.id.clone()),
            None => last
                .filter(|last| all.iter().any(|it| it.id == *last))
                .or_else(|| all.last().map(|it| it.id.clone())),
        };
        let id = id.ok_or_else(|| invalid("there is no such tab: open one with browser_open"))?;
        let attached = json!({ "targetId": id, "flatten": true });
        let attached = browser.call(None, "Target.attachToTarget", attached).await.map_err(failed)?;
        let session =
            attached["sessionId"].as_str().ok_or_else(|| failed("no session for the tab"))?.to_owned();
        self.used.lock().await.insert(project, id.clone());
        Ok(Tab { browser, id, session })
    }

    fn is_held(&self, project: Option<ProjectId>) -> bool {
        self.held.lock().unwrap_or_else(std::sync::PoisonError::into_inner).contains(&project)
    }

    /// One of the browser tools of an agent of `project`. Waits while the user controls the browser.
    pub async fn tool(
        &self,
        project: Option<ProjectId>,
        name: &str,
        arguments: &Value,
    ) -> Result<String, Failure> {
        let until = tokio::time::Instant::now() + HOLD;
        while self.is_held(project) {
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
            let browser = self.of(project).await?;
            let made =
                browser.call(None, "Target.createTarget", json!({ "url": url })).await.map_err(failed)?;
            let id = made["targetId"].as_str().ok_or_else(|| failed("no tab"))?.to_owned();
            let tab = self.tab(project, Some(&id)).await?;
            let loaded = tab.wait(None, LOADING).await?;
            let said = tab.state().await;
            tab.end().await;
            let note = if loaded { "" } else { " It has not finished loading yet." };
            return Ok(format!("{said}.{note} Read it with browser_read."));
        }
        if name == TABS {
            let browser = self.of(project).await?;
            let all = tabs(&browser).await?;
            let lines = all.iter().map(|it| format!("{}: \"{}\" at {}", it.id, it.title, it.url));
            return Ok(lines.collect::<Vec<_>>().join("\n"));
        }
        let tab = self.tab(project, named).await?;
        let done = self.use_tab(&tab, name, arguments).await;
        tab.end().await;
        done
    }

    async fn use_tab(&self, tab: &Tab, name: &str, arguments: &Value) -> Result<String, Failure> {
        match name {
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
                let what =
                    wanted.map_or_else(|| "The page has loaded".to_owned(), |it| format!("\"{it}\" shows"));
                Ok(if found {
                    format!("{what}. {}.", tab.state().await)
                } else {
                    format!("Not after {seconds} s: {}. {}.", what.to_lowercase(), tab.state().await)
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
                let png = tab.browser.picture(&tab.session).await.map_err(failed)?;
                std::fs::create_dir_all(&self.shots).map_err(failed)?;
                let stamp =
                    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
                let path = self.shots.join(format!("{}-{}.png", tab.id, stamp.as_millis()));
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
        let use_ = async |name: &str, arguments: Value| browsers.tool(None, name, &arguments).await;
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
        browsers.act(None, crucible_proto::BrowserAct::Hold { held: true }).await.unwrap();
        let giving = browsers.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(600)).await;
            giving.act(None, crucible_proto::BrowserAct::Hold { held: false }).await.unwrap();
        });
        let asked = tokio::time::Instant::now();
        use_(TABS, json!({})).await.unwrap();
        assert!(asked.elapsed() >= Duration::from_millis(500));
    }
}
