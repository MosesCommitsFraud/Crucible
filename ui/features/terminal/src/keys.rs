use crucible_term::{Held, Key};
use rune::{Key as Pressed, KeyEvent};

/// What a pressed key is for.
#[derive(Debug, PartialEq, Eq)]
pub enum Wish {
    Key(Key, Held),
    Write(String),
    Copy,
    /// The same, and nothing is selected afterwards.
    CopyOnce,
    Paste,
    Find,
    SelectAll,
    Look(To),
}

/// Where to look in what the program has written.
#[derive(Debug, PartialEq, Eq)]
pub enum To {
    PageUp,
    PageDown,
    Start,
    End,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum System {
    Mac,
    Windows,
    Linux,
}

impl System {
    pub const HERE: Self = if cfg!(target_os = "macos") {
        Self::Mac
    } else if cfg!(windows) {
        Self::Windows
    } else {
        Self::Linux
    };
}

/// What the keys depend on besides themselves.
#[derive(Clone, Copy, Debug)]
pub struct Now {
    pub system: System,
    pub selected: bool,
    /// A program fills the screen, with nothing above it. It knows what to do with its keys.
    pub full: bool,
    /// The old shell of Windows waits for a command.
    pub cmd: bool,
}

/// `None` leaves the key to the window. `base` is what the key writes without others held.
pub fn wish(event: &KeyEvent, base: Option<char>, now: Now) -> Option<Wish> {
    let mac = now.system == System::Mac;
    let mods = event.mods;
    let held = Held { shift: mods.shift, alt: mods.alt, control: mods.ctrl };
    let control = |letter| Some(Wish::Key(Key::Letter(letter), Held { control: true, ..Held::default() }));
    if mac && mods.cmd {
        return match event.key {
            Pressed::Command('c') => Some(Wish::Copy),
            Pressed::Command('v') => Some(Wish::Paste),
            Pressed::Command('a') if !mods.shift && !mods.alt => Some(Wish::SelectAll),
            Pressed::Home if mods.shift && !now.full => Some(Wish::Look(To::Start)),
            Pressed::End if mods.shift && !now.full => Some(Wish::Look(To::End)),
            // As in any other text field, with the keys a shell knows for it.
            Pressed::Left => control('a'),
            Pressed::Right => control('e'),
            Pressed::Backspace => control('u'),
            _ => None,
        };
    }
    let letter = match &event.key {
        Pressed::Command(letter) => Some(*letter),
        Pressed::Text(text) => base.or_else(|| text.chars().next()),
        _ => None,
    };
    if let Some(letter) = letter.filter(|_| mods.ctrl && (mac || !mods.alt)) {
        if mac || !mods.shift {
            match letter.to_ascii_lowercase() {
                // Pressed once more, it reaches the program and stops it.
                'c' if !mac && now.selected => return Some(Wish::CopyOnce),
                'v' if now.system == System::Windows => return Some(Wish::Paste),
                letter if now.cmd && !mods.alt => {
                    if let Some(wish) = for_cmd(letter) {
                        return Some(wish);
                    }
                }
                _ => {}
            }
            return Some(Wish::Key(Key::Letter(letter), Held { shift: false, ..held }));
        }
        // With Shift, the keys a program would get are the window's.
        return match letter.to_ascii_lowercase() {
            'c' => Some(Wish::Copy),
            'v' => Some(Wish::Paste),
            'f' => Some(Wish::Find),
            'a' => Some(Wish::SelectAll),
            _ => None,
        };
    }
    let alone = mods.alt && !mods.shift && !mods.ctrl;
    let shifted = mods.shift && !mods.alt && !now.full;
    let key = match &event.key {
        // On a Mac, Option writes other characters. Elsewhere, Ctrl and Alt together do that.
        Pressed::Text(text) if mac || !mods.alt || mods.ctrl => return Some(Wish::Write(text.clone())),
        Pressed::Text(_) => Key::Letter(letter?),
        Pressed::Insert if mods.shift => return Some(Wish::Paste),
        Pressed::Insert if !mac && mods.ctrl && !mods.alt => return Some(Wish::Copy),
        // By word, with the keys a shell knows for it.
        Pressed::Left if alone && now.cmd => return Some(Wish::Key(Key::Left, CONTROL)),
        Pressed::Right if alone && now.cmd => return Some(Wish::Key(Key::Right, CONTROL)),
        Pressed::Left if alone && !now.full => return Some(Wish::Key(Key::Letter('b'), held)),
        Pressed::Right if alone && !now.full => return Some(Wish::Key(Key::Letter('f'), held)),
        Pressed::PageUp if shifted && !mods.ctrl => return Some(Wish::Look(To::PageUp)),
        Pressed::PageDown if shifted && !mods.ctrl => return Some(Wish::Look(To::PageDown)),
        Pressed::Home if shifted && mods.ctrl && !mac => return Some(Wish::Look(To::Start)),
        Pressed::End if shifted && mods.ctrl && !mac => return Some(Wish::Look(To::End)),
        Pressed::Tab if mods.ctrl => return None,
        Pressed::Enter => Key::Enter,
        Pressed::Tab => Key::Tab,
        Pressed::Backspace => Key::Backspace,
        Pressed::Delete => Key::Delete,
        Pressed::Escape => Key::Escape,
        Pressed::Up => Key::Up,
        Pressed::Down => Key::Down,
        Pressed::Left => Key::Left,
        Pressed::Right => Key::Right,
        Pressed::Home => Key::Home,
        Pressed::End => Key::End,
        Pressed::PageUp => Key::PageUp,
        Pressed::PageDown => Key::PageDown,
        Pressed::Insert => Key::Insert,
        Pressed::Function(number) => Key::Function(*number),
        _ => return None,
    };
    Some(Wish::Key(key, held))
}

const CONTROL: Held = Held { shift: false, alt: false, control: true };

/// Other shells edit their line with these. This one has its own keys for the same.
fn for_cmd(letter: char) -> Option<Wish> {
    let (key, held) = match letter {
        'a' => (Key::Home, Held::default()),
        'e' => (Key::End, Held::default()),
        'b' => (Key::Left, Held::default()),
        'f' => (Key::Right, Held::default()),
        'p' => (Key::Up, Held::default()),
        'n' => (Key::Down, Held::default()),
        'd' => (Key::Delete, Held::default()),
        'u' => (Key::Home, CONTROL),
        'k' => (Key::End, CONTROL),
        'w' => (Key::Backspace, CONTROL),
        _ => return None,
    };
    Some(Wish::Key(key, held))
}

#[cfg(test)]
mod tests {
    use rune::Mods;

    use super::*;

    #[test]
    fn each_system_keeps_its_own_habits() {
        let none = Mods::default();
        let command = Mods { cmd: true, ..none };
        let (ctrl, both) = (Mods { ctrl: true, ..none }, Mods { ctrl: true, cmd: true, ..none });
        let text = |it: &str| Pressed::Text(it.into());
        let control = |it| Some(Wish::Key(Key::Letter(it), Held { control: true, ..Held::default() }));
        for (key, mods, base, mac, wanted) in [
            (text("ä"), none, None, true, Some(Wish::Write("ä".into()))),
            (Pressed::Command('c'), command, None, true, Some(Wish::Copy)),
            (Pressed::Command('b'), command, None, true, None),
            (Pressed::Backspace, command, None, true, control('u')),
            (text("c"), ctrl, Some('c'), true, control('c')),
            // Brackets on a German keyboard.
            (text("["), Mods { alt: true, ..none }, Some('5'), true, Some(Wish::Write("[".into()))),
            (text("["), Mods { alt: true, ..both }, Some('8'), false, Some(Wish::Write("[".into()))),
            (Pressed::Command('c'), both, None, false, control('c')),
            (Pressed::Command('c'), Mods { shift: true, ..both }, None, false, Some(Wish::Copy)),
            (Pressed::Command('f'), both, None, false, control('f')),
            (Pressed::Command('f'), Mods { shift: true, ..both }, None, false, Some(Wish::Find)),
            (Pressed::Command('j'), Mods { shift: true, ..both }, None, false, None),
            (Pressed::Insert, Mods { shift: true, ..none }, None, false, Some(Wish::Paste)),
            (Pressed::Tab, none, None, false, Some(Wish::Key(Key::Tab, Held::default()))),
            (Pressed::CapsLock, none, None, false, None),
        ] {
            let event = KeyEvent { key, mods };
            let system = if mac { System::Mac } else { System::Linux };
            let now = Now { system, selected: false, full: false, cmd: false };
            assert_eq!(wish(&event, base, now), wanted, "{event:?} on a Mac: {mac}");
        }
    }

    #[test]
    fn what_a_key_does_depends_on_what_is_there() {
        let shift = Mods { shift: true, ..Mods::default() };
        let alt = Mods { alt: true, ..Mods::default() };
        let command = Mods { cmd: true, ..Mods::default() };
        let ctrl = Mods { ctrl: true, cmd: true, ..Mods::default() };
        let both = Mods { shift: true, ..ctrl };
        let control = |it| Some(Wish::Key(Key::Letter(it), Held { control: true, ..Held::default() }));
        let held = Held { alt: true, ..Held::default() };
        let word = |it| Some(Wish::Key(Key::Letter(it), held));
        let shifted = |it| Some(Wish::Key(it, Held { shift: true, ..Held::default() }));
        let (mac, windows, linux) = (System::Mac, System::Windows, System::Linux);
        let at = |system| Now { system, selected: false, full: false, cmd: false };
        let cmd = Now { cmd: true, ..at(windows) };
        let selected = |system| Now { selected: true, ..at(system) };
        let full = |system| Now { full: true, ..at(system) };
        for (key, mods, now, wanted) in [
            (Pressed::Command('c'), ctrl, selected(windows), Some(Wish::CopyOnce)),
            (Pressed::Command('c'), ctrl, selected(linux), Some(Wish::CopyOnce)),
            (Pressed::Command('c'), ctrl, at(windows), control('c')),
            (Pressed::Command('c'), both, selected(windows), Some(Wish::Copy)),
            (Pressed::Command('c'), command, selected(mac), Some(Wish::Copy)),
            (Pressed::Command('v'), ctrl, at(windows), Some(Wish::Paste)),
            (Pressed::Command('a'), ctrl, cmd, Some(Wish::Key(Key::Home, Held::default()))),
            (Pressed::Command('u'), ctrl, cmd, Some(Wish::Key(Key::Home, CONTROL))),
            (Pressed::Command('c'), ctrl, cmd, control('c')),
            (Pressed::Left, alt, cmd, Some(Wish::Key(Key::Left, CONTROL))),
            (Pressed::Command('v'), ctrl, at(linux), control('v')),
            (Pressed::Insert, ctrl, at(linux), Some(Wish::Copy)),
            (Pressed::Command('a'), both, at(windows), Some(Wish::SelectAll)),
            (Pressed::Command('a'), ctrl, at(windows), control('a')),
            (Pressed::Command('a'), command, at(mac), Some(Wish::SelectAll)),
            (Pressed::PageUp, shift, at(windows), Some(Wish::Look(To::PageUp))),
            (Pressed::PageDown, shift, at(mac), Some(Wish::Look(To::PageDown))),
            (Pressed::PageUp, shift, full(linux), shifted(Key::PageUp)),
            (Pressed::Home, both, at(linux), Some(Wish::Look(To::Start))),
            (Pressed::End, Mods { shift: true, ..command }, at(mac), Some(Wish::Look(To::End))),
            (Pressed::Left, alt, at(windows), word('b')),
            (Pressed::Right, alt, at(mac), word('f')),
            (Pressed::Left, alt, full(windows), Some(Wish::Key(Key::Left, held))),
        ] {
            let event = KeyEvent { key, mods };
            assert_eq!(wish(&event, None, now), wanted, "{event:?} {now:?}");
        }
    }
}
