//! What the user does to a watched page, one after the other, and apart from what the page tells: a press can open
//! a dialog, and then Chromium only answers it once that is closed.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crucible_proto::{BrowserChoice, BrowserChoices, BrowserInput, BrowserSeen, Failure, PointerButton};
use serde_json::{Value, json};
use tokio::sync::mpsc;

use super::page::{Reach, Teller};
use super::{DRAWN, address, text};

/// Keeps the press on a menu from opening it: Chromium draws the menu beside the page, where no picture shows it.
const GUARD: &str = include_str!("guard_choices.js");
const OFFER: &str = include_str!("offer_choices.js");
const CHOOSE: &str = include_str!("choose.js");
/// Notes what the user copies, where the page cannot see it: the clipboard here is not the user's.
const COPIES: &str = include_str!("copies.js");
/// Marks the next place with the words, and tells how many there are.
const FIND: &str = include_str!("find.js");
/// The world of that script.
const APART: &str = "crucible-copies";
/// A larger menu is opened as Chromium does it.
const MOST_OPTIONS: usize = 2000;
const LONGEST_LABEL: usize = 150;

const CTRL: u8 = 2;
const META: u8 = 4;
const SHIFT: u8 = 8;

pub(super) struct Hands {
    reach: Reach,
    teller: Teller,
    /// Points wide and high, and pixels a point of the window.
    size: (u32, u32, f32),
    mobile: bool,
    held: PointerButton,
    /// The menu the pointer was pressed on.
    pressed: Option<String>,
    /// The menu whose options the window shows, by its number.
    offered: Option<(u64, String)>,
    last: u64,
}

fn millis() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or(Duration::ZERO).as_millis() as u64
}

fn frames(tree: &Value, found: &mut Vec<Value>) {
    found.push(tree["frame"]["id"].clone());
    for child in tree["childFrames"].as_array().into_iter().flatten() {
        frames(child, found);
    }
}

/// What a shortcut does to text, for a Chromium that does not know it by itself without a window.
pub(super) fn editing(key: &str, modifiers: u8) -> Option<&'static str> {
    let meta = match modifiers & !SHIFT {
        CTRL => false,
        META => true,
        _ => return None,
    };
    match key.to_ascii_lowercase().as_str() {
        "c" => Some("copy"),
        "x" => Some("cut"),
        "a" if meta => Some("selectAll"),
        "z" if meta => Some(if modifiers & SHIFT == 0 { "undo" } else { "redo" }),
        _ => None,
    }
}

impl Hands {
    pub fn new(reach: Reach, teller: Teller, size: (u32, u32, f32)) -> Self {
        let held = PointerButton::None;
        Self { reach, teller, size, mobile: false, held, pressed: None, offered: None, last: 0 }
    }

    pub async fn begin(&self) -> Result<(), Failure> {
        let copies = json!({ "source": COPIES, "worldName": APART, "runImmediately": true });
        self.reach.call("Page.addScriptToEvaluateOnNewDocument", copies).await?;
        self.size().await
    }

    /// Until the page is no longer watched.
    pub async fn work(mut self, mut given: mpsc::UnboundedReceiver<BrowserInput>) {
        let mut next = None;
        loop {
            let Some(input) = (match next.take() {
                Some(input) => Some(input),
                None => given.recv().await,
            }) else {
                return;
            };
            if matches!(input, BrowserInput::Move { .. }) {
                next = given.try_recv().ok();
                // Only the last of many places matters.
                if matches!(next, Some(BrowserInput::Move { .. })) {
                    continue;
                }
            }
            if let Err(failure) = self.take(input).await {
                log::debug!("the browser did not take what was done: {}", failure.message);
            }
        }
    }

    async fn size(&self) -> Result<(), Failure> {
        let (width, height, scale) = self.size;
        let (width, height) = (width.clamp(1, 8000), height.clamp(1, 8000));
        let mobile = self.mobile;
        let metrics =
            json!({ "width": width, "height": height, "deviceScaleFactor": DRAWN, "mobile": mobile });
        self.reach.call("Emulation.setDeviceMetricsOverride", metrics).await?;
        let touch = json!({ "enabled": mobile, "maxTouchPoints": 5 });
        self.reach.call("Emulation.setTouchEmulationEnabled", touch).await?;
        let touch = json!({ "enabled": mobile, "configuration": "mobile" });
        self.reach.call("Emulation.setEmitTouchEventsForMouse", touch).await?;
        let _ = self.reach.call("Page.stopScreencast", json!({})).await;
        // Without a size, Chromium makes the pictures one pixel a point.
        let scale = f64::from(scale).clamp(0.5, DRAWN);
        // It takes whole numbers only, and a screen at 125 % does not give any.
        let (wide, high) =
            ((f64::from(width) * scale).round() as u32, (f64::from(height) * scale).round() as u32);
        let format = json!({ "format": "jpeg", "quality": 80, "everyNthFrame": 1, "maxWidth": wide, "maxHeight": high });
        self.reach.call("Page.startScreencast", format).await?;
        Ok(())
    }

    async fn go(&self, by: i64) -> Result<(), Failure> {
        let history = self.reach.call("Page.getNavigationHistory", json!({})).await?;
        let at = history["currentIndex"].as_i64().unwrap_or_default() + by;
        if let Some(entry) = history["entries"].as_array().and_then(|it| it.get(usize::try_from(at).ok()?)) {
            self.reach.call("Page.navigateToHistoryEntry", json!({ "entryId": entry["id"] })).await?;
        }
        Ok(())
    }

    async fn point(
        &self,
        kind: &str,
        (x, y): (f32, f32),
        button: PointerButton,
        clicks: u8,
        modifiers: u8,
    ) -> Result<(), Failure> {
        // Which buttons are down after it, as the web counts them.
        let down = if kind == "mouseReleased" { PointerButton::None } else { button };
        let buttons = match down {
            PointerButton::None => 0,
            PointerButton::Left => 1,
            PointerButton::Right => 2,
            PointerButton::Middle => 4,
        };
        let button = match button {
            PointerButton::None => "none",
            PointerButton::Left => "left",
            PointerButton::Middle => "middle",
            PointerButton::Right => "right",
        };
        let pointer = json!({
            "type": kind, "x": x, "y": y, "button": button, "buttons": buttons, "clickCount": clicks,
            "modifiers": modifiers,
        });
        self.reach.call("Input.dispatchMouseEvent", pointer).await.map(drop)
    }

    async fn take(&mut self, input: BrowserInput) -> Result<(), Failure> {
        match input {
            BrowserInput::Move { x, y } => self.point("mouseMoved", (x, y), self.held, 0, 0).await?,
            BrowserInput::Press { x, y, button, clicks, modifiers } => {
                self.held = button;
                let left = button == PointerButton::Left;
                let menu = if left { self.guard(x, y).await } else { None };
                self.pressed.clone_from(&menu);
                let pressed = self.point("mousePressed", (x, y), button, clicks, modifiers).await;
                if let Some(menu) = menu {
                    self.on(&menu, "function () { this.stop() }", json!([])).await;
                }
                pressed?;
            }
            BrowserInput::Release { x, y, button, clicks, modifiers } => {
                self.held = PointerButton::None;
                self.point("mouseReleased", (x, y), button, clicks, modifiers).await?;
                if let Some(menu) = self.pressed.take() {
                    self.offer(menu).await;
                }
            }
            BrowserInput::Choose { id, at } => {
                if let Some((_, menu)) = self.offered.take_if(|it| it.0 == id) {
                    self.on(&menu, CHOOSE, json!([{ "value": at }])).await;
                }
            }
            BrowserInput::Wheel { x, y, dx, dy } => {
                let wheel = json!({ "type": "mouseWheel", "x": x, "y": y, "deltaX": dx, "deltaY": dy });
                self.reach.call("Input.dispatchMouseEvent", wheel).await?;
            }
            BrowserInput::Write { text } => {
                self.reach.call("Input.insertText", json!({ "text": text })).await?;
            }
            BrowserInput::Key { key, code, number, modifiers } => {
                self.key(&key, &code, number, modifiers).await?;
            }
            BrowserInput::Size { width, height, scale, mobile } => {
                self.size = (width, height, scale);
                self.mobile = mobile;
                self.size().await?;
            }
            BrowserInput::Scheme { dark } => {
                let value = dark.map_or("", |dark| if dark { "dark" } else { "light" });
                let media = json!({ "features": [{ "name": "prefers-color-scheme", "value": value }] });
                self.reach.call("Emulation.setEmulatedMedia", media).await?;
            }
            BrowserInput::Go { url } => {
                self.reach.call("Page.navigate", json!({ "url": address(&url) })).await?;
            }
            BrowserInput::Back => self.go(-1).await?,
            BrowserInput::Forward => self.go(1).await?,
            BrowserInput::Reload => {
                self.reach.call("Page.reload", json!({})).await?;
            }
            BrowserInput::ReloadAll => {
                self.reach.call("Page.reload", json!({ "ignoreCache": true })).await?;
            }
            BrowserInput::Stop => {
                self.reach.call("Page.stopLoading", json!({})).await?;
            }
            BrowserInput::Forget { cookies } => {
                let what = if cookies { "Network.clearBrowserCookies" } else { "Network.clearBrowserCache" };
                self.reach.call(what, json!({})).await?;
            }
            BrowserInput::Find { words, back, on } => {
                let find = format!("({FIND})({}, {back}, {on})", json!(words));
                let find = json!({ "expression": find, "returnByValue": true });
                let found = self.reach.call("Runtime.evaluate", find).await?;
                let told = |at: usize| {
                    let told = found["result"]["value"][at].as_u64().unwrap_or_default();
                    u32::try_from(told).unwrap_or(u32::MAX)
                };
                self.teller.tell(Some(BrowserSeen::Found(told(0)))).await;
                self.teller.tell(Some(BrowserSeen::FoundAt(told(1)))).await;
            }
            BrowserInput::Answer(_)
            | BrowserInput::Keep { .. }
            | BrowserInput::Shoot
            | BrowserInput::Film { .. } => {}
        }
        Ok(())
    }

    async fn key(&self, key: &str, code: &str, number: u32, modifiers: u8) -> Result<(), Failure> {
        // Enter and Tab also write, unless a modifier makes them a shortcut.
        let written = match key {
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
        let edits = editing(key, modifiers);
        if let Some(edits) = edits {
            down["commands"] = json!([edits]);
        }
        let since = millis();
        self.reach.call("Input.dispatchKeyEvent", down).await?;
        let until = millis();
        let up = json!({ "type": "keyUp", "key": key, "code": code, "windowsVirtualKeyCode": number, "modifiers": modifiers });
        self.reach.call("Input.dispatchKeyEvent", up).await?;
        if matches!(edits, Some("copy" | "cut"))
            && let Some(copied) = self.copied(since, until).await
        {
            self.teller.tell(Some(BrowserSeen::Copied(copied))).await;
        }
        Ok(())
    }

    /// What was copied in the page between two moments. Not from a frame that runs in a process of its own.
    async fn copied(&self, since: u64, until: u64) -> Option<String> {
        let tree = self.reach.soon("Page.getFrameTree", json!({})).await?;
        let mut all = Vec::new();
        frames(&tree["frameTree"], &mut all);
        for frame in all {
            let world = json!({ "frameId": frame, "worldName": APART });
            let Some(world) = self.reach.soon("Page.createIsolatedWorld", world).await else { continue };
            let taken = json!({
                "contextId": world["executionContextId"],
                "expression": format!("globalThis.takeCopy?.({since}, {until}) ?? ''"),
                "returnByValue": true,
            });
            let Some(taken) = self.reach.soon("Runtime.evaluate", taken).await else { continue };
            let taken = text(&taken["result"]["value"]);
            if !taken.is_empty() {
                return Some(taken);
            }
        }
        None
    }

    async fn on(&self, object: &str, function: &str, arguments: Value) -> Option<Value> {
        let call = json!({
            "objectId": object, "functionDeclaration": function, "arguments": arguments,
            "returnByValue": true, "userGesture": true,
        });
        Some(self.reach.soon("Runtime.callFunctionOn", call).await?["result"]["value"].clone())
    }

    async fn guard(&self, x: f32, y: f32) -> Option<String> {
        let guard = json!({ "expression": format!("({GUARD})({x}, {y}, {MOST_OPTIONS})") });
        let guard = self.reach.soon("Runtime.evaluate", guard).await?;
        guard["result"]["objectId"].as_str().map(str::to_owned)
    }

    /// Shows the options of the menu in the window. Only after the press, since the page may change them with it.
    async fn offer(&mut self, menu: String) {
        let asked = json!([{ "value": LONGEST_LABEL }, { "value": MOST_OPTIONS }]);
        let Some(told) = self.on(&menu, OFFER, asked).await.filter(|it| !it.is_null()) else { return };
        let options: Vec<BrowserChoice> = serde_json::from_value(told["options"].clone()).unwrap_or_default();
        let place = ["x", "y", "width", "height"].map(|it| told[it].as_f64().unwrap_or_default() as f32);
        let chosen = told["selectedIndex"].as_u64().and_then(|it| u32::try_from(it).ok());
        self.last += 1;
        self.offered = Some((self.last, menu));
        let choices = BrowserChoices { id: self.last, options, chosen, place };
        self.teller.tell(Some(BrowserSeen::Choices(Some(choices)))).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_that_edit_are_named_for_chromium() {
        assert_eq!(editing("c", CTRL), Some("copy"));
        assert_eq!(editing("X", META), Some("cut"));
        assert_eq!(editing("a", CTRL), None);
        assert_eq!(editing("z", META | SHIFT), Some("redo"));
        assert_eq!(editing("c", CTRL | META), None);
        assert_eq!(editing("c", 0), None);
    }
}
