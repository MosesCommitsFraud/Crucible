//! What an agent does in a tab besides clicking and typing.

use std::time::Duration;

use crucible_browser::Event;
use crucible_proto::{BrowserColors, BrowserWish, Failure};
use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedReceiver;

use super::DRAWN;
use super::agents::{Tab, invalid, text};
use super::page::Reach;

/// How a dragged pointer moves: many pages only see a drag in steps.
const STEPS: u32 = 8;
/// How far a page scrolls if nothing is said.
const SCROLLED: f64 = 600.0;

/// Chooses options of a `<select>` by value or label. Gives the labels that are chosen then, or null.
const SELECT: &str = "function (wanted) {
  if (!(this instanceof HTMLSelectElement) || this.disabled) return null;
  const fits = option => !option.disabled && (wanted.includes(option.value) || wanted.includes(option.label.trim()));
  const found = [...this.options].filter(fits);
  if (found.length === 0) return null;
  if (this.multiple) for (const it of this.options) it.selected = found.includes(it);
  else found[0].selected = true;
  this.dispatchEvent(new Event('input', { bubbles: true, composed: true }));
  this.dispatchEvent(new Event('change', { bubbles: true }));
  return [...this.selectedOptions].map(it => it.label);
}";

/// `code`, and the number Windows has for it.
fn named_key(key: &str) -> Option<(&'static str, u32)> {
    Some(match key {
        "Enter" => ("Enter", 13),
        "Tab" => ("Tab", 9),
        "Escape" => ("Escape", 27),
        "Backspace" => ("Backspace", 8),
        "Delete" => ("Delete", 46),
        "Insert" => ("Insert", 45),
        " " => ("Space", 32),
        "ArrowLeft" => ("ArrowLeft", 37),
        "ArrowUp" => ("ArrowUp", 38),
        "ArrowRight" => ("ArrowRight", 39),
        "ArrowDown" => ("ArrowDown", 40),
        "PageUp" => ("PageUp", 33),
        "PageDown" => ("PageDown", 34),
        "End" => ("End", 35),
        "Home" => ("Home", 36),
        "F1" => ("F1", 112),
        "F2" => ("F2", 113),
        "F3" => ("F3", 114),
        "F4" => ("F4", 115),
        "F5" => ("F5", 116),
        "F6" => ("F6", 117),
        "F7" => ("F7", 118),
        "F8" => ("F8", 119),
        "F9" => ("F9", 120),
        "F10" => ("F10", 121),
        "F11" => ("F11", 122),
        "F12" => ("F12", 123),
        _ => return None,
    })
}

/// A key for Chromium, pressed: as the web names it, with the modifiers as the web counts them.
fn key_down(key: &str, modifiers: u8) -> Option<Value> {
    let key = match key {
        "Space" => " ",
        "Esc" => "Escape",
        "Return" => "Enter",
        "Up" | "Down" | "Left" | "Right" => &format!("Arrow{key}"),
        key => key,
    };
    let letter = {
        let mut letters = key.chars();
        letters.next().filter(|_| letters.next().is_none())
    };
    let (code, number) = match (named_key(key), letter) {
        (Some((code, number)), _) => (code.to_owned(), number),
        (None, Some(it)) if it.is_ascii_alphabetic() => {
            let it = it.to_ascii_uppercase();
            (format!("Key{it}"), it.into())
        }
        (None, Some(it)) if it.is_ascii_digit() => (format!("Digit{it}"), it.into()),
        (None, Some(_)) => (String::new(), 0),
        (None, None) => return None,
    };
    // With a modifier it is a shortcut and writes nothing.
    let writes = modifiers & 7 == 0;
    let written = match (key, letter) {
        ("Enter", _) => Some("\r".to_owned()),
        ("Tab", _) => Some("\t".to_owned()),
        (_, Some(it)) => Some(it.to_string()),
        _ => None,
    };
    let mut down = json!({ "type": "rawKeyDown", "key": key, "code": code, "windowsVirtualKeyCode": number, "modifiers": modifiers });
    if let Some(written) = written.filter(|_| writes) {
        down["type"] = "keyDown".into();
        down["text"] = written.into();
    }
    if let Some(edits) = super::hands::editing(key, modifiers) {
        down["commands"] = json!([edits]);
    }
    Some(down)
}

fn strings<'a>(arguments: &'a Value, key: &str) -> Vec<&'a str> {
    arguments[key].as_array().into_iter().flatten().filter_map(Value::as_str).collect()
}

fn modifiers(arguments: &Value) -> u8 {
    let bit = |it: &str| match it {
        "alt" => 1,
        "ctrl" => 2,
        "meta" => 4,
        "shift" => 8,
        _ => 0,
    };
    strings(arguments, "modifiers").into_iter().map(bit).fold(0, std::ops::BitOr::bitor)
}

fn element(arguments: &Value) -> Result<u64, Failure> {
    let number = arguments["element"].as_u64();
    number.ok_or_else(|| invalid("give the element's number from browser_read"))
}

/// What an agent wants a tab to look like.
pub(super) fn wish(arguments: &Value) -> Result<BrowserWish, Failure> {
    let side = |name: &str| arguments[name].as_u64().map(|it| u32::try_from(it).unwrap_or(u32::MAX));
    let size = match (side("width"), side("height")) {
        (Some(width), Some(height)) => Some((width.clamp(240, 3840), height.clamp(240, 3840))),
        (None, None) => None,
        _ => return Err(invalid("give the width and the height")),
    };
    let colors = match text(arguments, "colors") {
        Some("light") => Some(BrowserColors::Light),
        Some("dark") => Some(BrowserColors::Dark),
        Some("system") => Some(BrowserColors::System),
        Some(_) => return Err(invalid("colors are light, dark or system")),
        None => None,
    };
    let wish = BrowserWish { size, fill: size.is_none() && arguments["fill"] == true, colors };
    if wish == BrowserWish::default() { Err(invalid("give a size or colors")) } else { Ok(wish) }
}

impl Tab {
    /// Takes what is there onto an element. What the page lets the system drag is taken from Chromium and handed back
    /// to it, as there is no hand of the system here.
    async fn drag(
        &self,
        hand: &Reach,
        mut heard: UnboundedReceiver<Event>,
        from: (f64, f64),
        onto: u64,
    ) -> Result<(), Failure> {
        const SHOW: &str = "function () { this.scrollIntoView({ block: 'nearest', inline: 'nearest', behavior: 'instant' }) }";
        let mouse = async |kind: &str, (x, y): (f64, f64), held: u8| {
            let pointer =
                json!({ "type": kind, "x": x, "y": y, "button": "left", "buttons": held, "clickCount": 1 });
            hand.call("Input.dispatchMouseEvent", pointer).await
        };
        hand.call("Input.setInterceptDrags", json!({ "enabled": true })).await?;
        mouse("mouseMoved", from, 0).await?;
        mouse("mousePressed", from, 1).await?;
        // Far enough that it counts as a drag.
        mouse("mouseMoved", (from.0 + 6.0, from.1 + 6.0), 1).await?;
        // The place may be out of sight as long as what is dragged is seen.
        self.on(onto, SHOW, json!([])).await?;
        let to = self.seen(onto).await?;
        let mut carried = None;
        for step in 1..=STEPS {
            let part = f64::from(step) / f64::from(STEPS);
            let at = (from.0 + (to.0 - from.0) * part, from.1 + (to.1 - from.1) * part);
            mouse("mouseMoved", at, 1).await?;
            tokio::time::sleep(Duration::from_millis(20)).await;
            while let Ok(event) = heard.try_recv() {
                if event.method == "Input.dragIntercepted" {
                    carried = Some(event.params["data"].clone());
                }
            }
            if carried.is_some() {
                break;
            }
        }
        if let Some(data) = carried {
            for kind in ["dragEnter", "dragOver", "drop"] {
                let event = json!({ "type": kind, "x": to.0, "y": to.1, "data": data });
                hand.call("Input.dispatchDragEvent", event).await?;
            }
        }
        mouse("mouseReleased", to, 0).await?;
        self.point(to, false);
        Ok(())
    }

    /// Makes the tab as wanted. Only where no window does.
    pub(super) async fn look(&self, wish: &BrowserWish) -> Result<(), Failure> {
        if let Some((width, height)) = wish.size {
            let size =
                json!({ "width": width, "height": height, "deviceScaleFactor": DRAWN, "mobile": false });
            self.call("Emulation.setDeviceMetricsOverride", size).await?;
        } else if wish.fill {
            self.call("Emulation.clearDeviceMetricsOverride", json!({})).await?;
        }
        if let Some(colors) = wish.colors {
            let value = match colors {
                BrowserColors::Light => "light",
                BrowserColors::Dark => "dark",
                BrowserColors::System => "",
            };
            let media = json!({ "features": [{ "name": "prefers-color-scheme", "value": value }] });
            self.call("Emulation.setEmulatedMedia", media).await?;
        }
        Ok(())
    }

    pub(super) async fn go(&self, arguments: &Value) -> Result<(), Failure> {
        let by = match (text(arguments, "url"), text(arguments, "to")) {
            (Some(url), None) => {
                let went = self.call("Page.navigate", json!({ "url": super::address(url) })).await?;
                return match went["errorText"].as_str().filter(|it| !it.is_empty()) {
                    // Then a file is loaded and the page stays.
                    Some("net::ERR_ABORTED") | None => Ok(()),
                    Some(said) => Err(invalid(&format!("the page did not load: {said}"))),
                };
            }
            (None, Some("reload")) => return self.call("Page.reload", json!({})).await.map(drop),
            (None, Some("back")) => -1,
            (None, Some("forward")) => 1,
            _ => return Err(invalid("give either url or to: back, forward or reload")),
        };
        let history = self.call("Page.getNavigationHistory", json!({})).await?;
        let at = history["currentIndex"].as_i64().unwrap_or_default() + by;
        let entry = usize::try_from(at).ok().and_then(|at| history["entries"].as_array()?.get(at));
        let entry = entry.ok_or_else(|| invalid("there is no page that way"))?;
        self.call("Page.navigateToHistoryEntry", json!({ "entryId": entry["id"] })).await.map(drop)
    }

    /// Says in a few words what was done.
    pub(super) async fn act(&self, arguments: &Value) -> Result<String, Failure> {
        match text(arguments, "do").unwrap_or_default() {
            "hover" => {
                let at = self.place(element(arguments)?).await?;
                self.point(at, false);
                let pointer = json!({ "type": "mouseMoved", "x": at.0, "y": at.1 });
                self.call("Input.dispatchMouseEvent", pointer).await?;
                Ok("The pointer is there".into())
            }
            "press" => {
                let key = text(arguments, "key").ok_or_else(|| invalid("give the key"))?;
                let down = key_down(key, modifiers(arguments));
                let down =
                    down.ok_or_else(|| invalid("there is no such key: give it as the web names it"))?;
                let mut up = down.clone();
                up["type"] = "keyUp".into();
                for only_down in ["text", "commands"] {
                    up.as_object_mut().map(|it| it.remove(only_down));
                }
                self.call("Input.dispatchKeyEvent", down).await?;
                self.call("Input.dispatchKeyEvent", up).await?;
                self.wait(None, Duration::from_secs(5)).await?;
                Ok(format!("Pressed {key}"))
            }
            "scroll" => {
                let at = match arguments["element"].as_u64() {
                    Some(number) => self.place(number).await?,
                    None => {
                        let middle = self.run("[innerWidth / 2, innerHeight / 2]").await?;
                        (middle[0].as_f64().unwrap_or_default(), middle[1].as_f64().unwrap_or_default())
                    }
                };
                let (down, right) = (arguments["down"].as_f64(), arguments["right"].as_f64());
                let down = down.unwrap_or(if right.is_none() { SCROLLED } else { 0.0 });
                let wheel = json!({ "type": "mouseWheel", "x": at.0, "y": at.1, "deltaX": right.unwrap_or(0.0), "deltaY": down });
                self.call("Input.dispatchMouseEvent", wheel).await?;
                // It moves smoothly.
                tokio::time::sleep(Duration::from_millis(300)).await;
                let now = self.run(
                    "[Math.round(scrollY), Math.round(document.documentElement.scrollHeight - innerHeight)]",
                );
                let now = now.await?;
                Ok(format!("Scrolled. The page is at {} of {}", now[0], now[1]))
            }
            "select" => {
                let wanted = strings(arguments, "values");
                let chosen = self.on(element(arguments)?, SELECT, json!([{ "value": wanted }])).await?;
                let chosen = chosen.as_array().ok_or_else(|| {
                    invalid(
                        "no such choice there, or it is no <select>: click a menu of another kind instead",
                    )
                })?;
                let chosen: Vec<_> = chosen.iter().filter_map(Value::as_str).collect();
                Ok(format!("Chosen: {}", chosen.join(", ")))
            }
            "drag" => {
                let onto = arguments["onto"].as_u64().ok_or_else(|| invalid("give onto"))?;
                let from = self.place(element(arguments)?).await?;
                self.point(from, true);
                let (hand, heard) = self.apart().await?;
                let dragged = self.unless_asked(self.drag(&hand, heard, from, onto)).await;
                self.leave(hand).await;
                dragged?;
                Ok("Dragged".into())
            }
            "upload" => {
                let paths = strings(arguments, "paths");
                if let Some(missing) = paths.iter().find(|it| !std::path::Path::new(it).is_file()) {
                    return Err(invalid(&format!("there is no file {missing}")));
                }
                let field = self.object(element(arguments)?).await?;
                let given = json!({ "files": paths, "objectId": field });
                self.call("DOM.setFileInputFiles", given).await?;
                Ok(format!("The page has {} files", paths.len()))
            }
            _ => Err(invalid("do is hover, press, scroll, select, drag or upload")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_told_as_the_web_names_them() {
        let enter = key_down("Return", 0).unwrap();
        assert_eq!(
            (&enter["key"], &enter["text"], &enter["type"]),
            (&json!("Enter"), &json!("\r"), &json!("keyDown"))
        );
        let all = key_down("a", 2).unwrap();
        assert_eq!(
            (&all["code"], &all["type"], all.get("text")),
            (&json!("KeyA"), &json!("rawKeyDown"), None)
        );
        assert_eq!(key_down("Down", 0).unwrap()["windowsVirtualKeyCode"], 40);
        assert_eq!(key_down("ß", 0).unwrap()["text"], "ß");
        assert_eq!(key_down("Entr", 0), None);
    }

    #[test]
    fn a_wish_needs_both_sides_or_colors() {
        assert_eq!(wish(&json!({ "width": 390, "height": 100 })).unwrap().size, Some((390, 240)));
        assert!(wish(&json!({ "width": 390 })).is_err() && wish(&json!({})).is_err());
        assert_eq!(wish(&json!({ "colors": "dark" })).unwrap().colors, Some(BrowserColors::Dark));
        assert!(wish(&json!({ "fill": true })).unwrap().fill);
    }
}
