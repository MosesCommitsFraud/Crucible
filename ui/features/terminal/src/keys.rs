use crucible_term::{Held, Key};
use rune::{Key as Pressed, KeyEvent};

/// What a pressed key is for.
#[derive(Debug, PartialEq, Eq)]
pub enum Wish {
    Key(Key, Held),
    Write(String),
    Copy,
    Paste,
    Find,
}

/// `None` leaves the key to the window. `base` is what the key writes without others held.
pub fn wish(event: &KeyEvent, base: Option<char>, mac: bool) -> Option<Wish> {
    let mods = event.mods;
    let held = Held { shift: mods.shift, alt: mods.alt, control: mods.ctrl };
    let control = |letter| Some(Wish::Key(Key::Letter(letter), Held { control: true, ..Held::default() }));
    if mac && mods.cmd {
        return match event.key {
            Pressed::Command('c') => Some(Wish::Copy),
            Pressed::Command('v') => Some(Wish::Paste),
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
            return Some(Wish::Key(Key::Letter(letter), Held { shift: false, ..held }));
        }
        // With Shift, the keys a program would get are the window's.
        return match letter.to_ascii_lowercase() {
            'c' => Some(Wish::Copy),
            'v' => Some(Wish::Paste),
            'f' => Some(Wish::Find),
            _ => None,
        };
    }
    let key = match &event.key {
        // On a Mac, Option writes other characters. Elsewhere, Ctrl and Alt together do that.
        Pressed::Text(text) if mac || !mods.alt || mods.ctrl => return Some(Wish::Write(text.clone())),
        Pressed::Text(_) => Key::Letter(letter?),
        Pressed::Insert if mods.shift => return Some(Wish::Paste),
        Pressed::Left if mac && mods.alt => return Some(Wish::Key(Key::Letter('b'), held)),
        Pressed::Right if mac && mods.alt => return Some(Wish::Key(Key::Letter('f'), held)),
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
            assert_eq!(wish(&event, base, mac), wanted, "{event:?} on a Mac: {mac}");
        }
    }
}
