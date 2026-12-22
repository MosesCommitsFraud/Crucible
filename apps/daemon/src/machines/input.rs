//! What an agent does on a screen, as the pointer and the keys of VNC.

use crucible_client::rfb::keysym;
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Button {
    #[default]
    Left,
    Middle,
    Right,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Action {
    Move {
        x: f64,
        y: f64,
    },
    Click {
        x: f64,
        y: f64,
        #[serde(default)]
        button: Button,
        #[serde(default)]
        double: bool,
    },
    Drag {
        x: f64,
        y: f64,
        to_x: f64,
        to_y: f64,
        #[serde(default)]
        button: Button,
    },
    Scroll {
        x: f64,
        y: f64,
        #[serde(default)]
        dx: i32,
        #[serde(default)]
        dy: i32,
    },
    Type {
        text: String,
    },
    Key {
        keys: String,
    },
    Wait {
        ms: u64,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Pointer { x: u16, y: u16, buttons: u8 },
    Key { symbol: u32, down: bool },
    Wait(u64),
}

/// Guests miss a press and its release that come at once.
const GAP: u64 = 30;
const DRAG: u16 = 10;
const SHIFT: u32 = 0xffe1;
const MOST_WAIT: u64 = 10_000;
const MOST_TURNS: i32 = 50;

impl Button {
    fn bit(self) -> u8 {
        match self {
            Self::Left => 1,
            Self::Middle => 2,
            Self::Right => 4,
        }
    }
}

/// The key with this name, or the one that writes this character.
fn named(name: &str) -> Option<u32> {
    let known = match name.to_lowercase().as_str() {
        "enter" | "return" => 0xff0d,
        "tab" => 0xff09,
        "escape" | "esc" => 0xff1b,
        "backspace" => 0xff08,
        "delete" | "del" => 0xffff,
        "insert" | "ins" => 0xff63,
        "home" => 0xff50,
        "end" => 0xff57,
        "pageup" | "pgup" => 0xff55,
        "pagedown" | "pgdn" => 0xff56,
        "left" => 0xff51,
        "up" => 0xff52,
        "right" => 0xff53,
        "down" => 0xff54,
        "space" => 0x20,
        "plus" => 0x2b,
        "print" | "printscreen" => 0xff61,
        "menu" => 0xff67,
        "capslock" => 0xffe5,
        "shift" => SHIFT,
        "ctrl" | "control" => 0xffe3,
        "alt" => 0xffe9,
        "altgr" => 0xffea,
        "win" | "super" | "cmd" | "meta" => 0xffeb,
        other => {
            let number = other.strip_prefix('f').and_then(|it| it.parse::<u32>().ok());
            if let Some(number) = number.filter(|it| (1..=12).contains(it)) {
                return Some(0xffbd + number);
            }
            let mut signs = other.chars();
            return signs.next().filter(|it| signs.next().is_none() && !it.is_control()).map(keysym);
        }
    };
    Some(known)
}

/// The keys of `ctrl+shift+a`. All but the last are held.
fn combined(keys: &str) -> Result<Vec<u32>, String> {
    // In `ctrl++` the last one is the key itself.
    let keys = match keys.trim().strip_suffix("++") {
        Some(held) => format!("{held}+plus"),
        None => keys.trim().to_owned(),
    };
    let all = keys.split('+').map(|it| named(it.trim()).ok_or_else(|| format!("there is no key \"{it}\"")));
    let all = all.collect::<Result<Vec<_>, _>>()?;
    let held = &all[..all.len().saturating_sub(1)];
    if held.iter().any(|it| !(0xffe1..=0xffec).contains(it)) {
        return Err(format!("only ctrl, alt, shift and win can come before the last key of \"{keys}\""));
    }
    Ok(all)
}

/// What a keyboard writes with Shift. Servers that turn characters into keys want it held for these.
fn is_shifted(sign: char) -> bool {
    sign.is_ascii_uppercase() || "~!@#$%^&*()_+{}|:\"<>?".contains(sign)
}

/// The steps for `actions`. Their places are on a picture that shows a screen of `size` so many times smaller as
/// `scale` says.
pub fn plan(actions: &[Action], size: (u16, u16), scale: f64) -> Result<Vec<Step>, String> {
    let at = |x: f64, y: f64| {
        let on =
            |it: f64, most: u16| (it * scale).round().clamp(0.0, f64::from(most.saturating_sub(1))) as u16;
        (on(x, size.0), on(y, size.1))
    };
    let pointer = |(x, y): (u16, u16), buttons: u8| Step::Pointer { x, y, buttons };
    let key = |symbol: u32, down: bool| Step::Key { symbol, down };
    let mut steps = Vec::new();
    for action in actions {
        match action {
            Action::Move { x, y } => steps.push(pointer(at(*x, *y), 0)),
            Action::Click { x, y, button, double } => {
                let place = at(*x, *y);
                steps.push(pointer(place, 0));
                for _ in 0..if *double { 2 } else { 1 } {
                    let click =
                        [Step::Wait(GAP), pointer(place, button.bit()), Step::Wait(GAP), pointer(place, 0)];
                    steps.extend(click);
                }
            }
            Action::Drag { x, y, to_x, to_y, button } => {
                let (from, to) = (at(*x, *y), at(*to_x, *to_y));
                steps.extend([pointer(from, 0), Step::Wait(GAP), pointer(from, button.bit())]);
                // Many programs begin to drag only once the pointer moves.
                for step in 1..=DRAG {
                    let part = f64::from(step) / f64::from(DRAG);
                    let between =
                        |a: u16, b: u16| (f64::from(a) + (f64::from(b) - f64::from(a)) * part) as u16;
                    let place = (between(from.0, to.0), between(from.1, to.1));
                    steps.extend([Step::Wait(GAP / 2), pointer(place, button.bit())]);
                }
                steps.extend([Step::Wait(GAP), pointer(to, 0)]);
            }
            Action::Scroll { x, y, dx, dy } => {
                let place = at(*x, *y);
                steps.push(pointer(place, 0));
                for (turns, on, back) in [(*dy, 16, 8), (*dx, 64, 32)] {
                    let turns = turns.clamp(-MOST_TURNS, MOST_TURNS);
                    for _ in 0..turns.abs() {
                        steps.extend([pointer(place, if turns > 0 { on } else { back }), pointer(place, 0)]);
                    }
                }
            }
            Action::Type { text } => {
                for sign in text.replace("\r\n", "\n").chars() {
                    let symbol = match sign {
                        '\n' => 0xff0d,
                        '\t' => 0xff09,
                        it if it.is_control() => continue,
                        it => keysym(it),
                    };
                    let shift = is_shifted(sign);
                    steps.extend(shift.then(|| key(SHIFT, true)));
                    steps.extend([key(symbol, true), key(symbol, false)]);
                    steps.extend(shift.then(|| key(SHIFT, false)));
                }
            }
            Action::Key { keys } => {
                let all = combined(keys)?;
                steps.extend(all.iter().map(|it| key(*it, true)));
                steps.push(Step::Wait(GAP));
                steps.extend(all.iter().rev().map(|it| key(*it, false)));
            }
            Action::Wait { ms } => steps.push(Step::Wait((*ms).min(MOST_WAIT))),
        }
    }
    Ok(steps)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steps(actions: &str) -> Result<Vec<Step>, String> {
        plan(&serde_json::from_str::<Vec<Action>>(actions).unwrap(), (3200, 1800), 2.0)
    }

    #[test]
    fn a_click_is_where_the_picture_showed_it_and_never_beside_the_screen() {
        let click = steps(r#"[{"type":"click","x":100,"y":50}]"#).unwrap();
        let at = |buttons| Step::Pointer { x: 200, y: 100, buttons };
        assert_eq!(click, [at(0), Step::Wait(GAP), at(1), Step::Wait(GAP), at(0)]);
        let beside = steps(r#"[{"type":"move","x":-5,"y":9999}]"#).unwrap();
        assert_eq!(beside, [Step::Pointer { x: 0, y: 1799, buttons: 0 }]);
        let twice = steps(r#"[{"type":"click","x":1,"y":1,"button":"right","double":true}]"#).unwrap();
        assert_eq!(twice.iter().filter(|it| matches!(it, Step::Pointer { buttons: 4, .. })).count(), 2);
    }

    #[test]
    fn a_drag_ends_with_the_button_let_go() {
        let drag = steps(r#"[{"type":"drag","x":0,"y":0,"to_x":100,"to_y":10}]"#).unwrap();
        assert_eq!(drag.last(), Some(&Step::Pointer { x: 200, y: 20, buttons: 0 }));
        assert!(drag.contains(&Step::Pointer { x: 100, y: 10, buttons: 1 }));
    }

    #[test]
    fn keys_are_held_in_order() {
        let keys = |it: &str| combined(it).unwrap();
        assert_eq!(keys("ctrl+alt+delete"), [0xffe3, 0xffe9, 0xffff]);
        assert_eq!(
            (keys("F5"), keys("ctrl++"), keys("win")),
            (vec![0xffc2], vec![0xffe3, 0x2b], vec![0xffeb])
        );
        assert_eq!(keys("shift+A"), [SHIFT, 0x61]);
        assert!(combined("a+b").is_err() && combined("ctrl+nothing").is_err() && combined("").is_err());
        let typed = steps(r#"[{"type":"type","text":"A\n"}]"#).unwrap();
        let key = |symbol, down| Step::Key { symbol, down };
        let enter = [key(0xff0d, true), key(0xff0d, false)];
        assert_eq!(typed[..4], [key(SHIFT, true), key(0x41, true), key(0x41, false), key(SHIFT, false)]);
        assert_eq!(typed[4..], enter);
    }

    #[test]
    fn a_wheel_turns_down_for_more() {
        let turned = steps(r#"[{"type":"scroll","x":0,"y":0,"dy":2,"dx":-1}]"#).unwrap();
        let buttons: Vec<u8> = turned
            .iter()
            .filter_map(|it| match it {
                Step::Pointer { buttons, .. } if *buttons > 0 => Some(*buttons),
                _ => None,
            })
            .collect();
        assert_eq!(buttons, [16, 16, 32]);
    }
}
