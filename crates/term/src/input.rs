use alacritty_terminal::term::TermMode;

use crate::Screen;

/// A key that writes no text by itself, or one that is held together with others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Letter(char),
    Enter,
    Tab,
    Backspace,
    Escape,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Insert,
    Delete,
    /// From 1 to 12.
    Function(u8),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Held {
    pub shift: bool,
    pub alt: bool,
    pub control: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Middle,
    Right,
    WheelUp,
    WheelDown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Down,
    Up,
    /// Moved while the button is held.
    Drag,
}

impl Screen {
    /// What the program gets for a key. `None` if there is nothing to send.
    pub fn key(&self, key: Key, held: Held) -> Option<Vec<u8>> {
        let application = self.term.mode().contains(TermMode::APP_CURSOR);
        // One more than the sum of shift, alt and control.
        let with = 1 + u8::from(held.shift) + 2 * u8::from(held.alt) + 4 * u8::from(held.control);
        let cursor = |letter: char| match with {
            1 if application => format!("\x1bO{letter}"),
            1 => format!("\x1b[{letter}"),
            _ => format!("\x1b[1;{with}{letter}"),
        };
        let numbered = |number: u8| match with {
            1 => format!("\x1b[{number}~"),
            _ => format!("\x1b[{number};{with}~"),
        };
        let text = match key {
            Key::Letter(letter) => {
                let letter = if held.control { control(letter)? } else { letter };
                return Some(alt(held, &letter.to_string()));
            }
            // With shift or alt, many programs expect a new line instead of sending.
            Key::Enter if held.shift || held.alt => "\x1b\r".into(),
            Key::Enter => "\r".into(),
            Key::Tab if held.shift => "\x1b[Z".into(),
            Key::Tab => return Some(alt(held, "\t")),
            Key::Backspace if held.control => return Some(alt(held, "\x08")),
            Key::Backspace => return Some(alt(held, "\x7f")),
            Key::Escape => return Some(alt(held, "\x1b")),
            Key::Up => cursor('A'),
            Key::Down => cursor('B'),
            Key::Right => cursor('C'),
            Key::Left => cursor('D'),
            Key::Home => cursor('H'),
            Key::End => cursor('F'),
            Key::Insert => numbered(2),
            Key::Delete => numbered(3),
            Key::PageUp => numbered(5),
            Key::PageDown => numbered(6),
            Key::Function(number @ 1..=4) => {
                let letter = char::from(b'P' + number - 1);
                if with == 1 { format!("\x1bO{letter}") } else { format!("\x1b[1;{with}{letter}") }
            }
            Key::Function(number @ 5..=12) => {
                numbered([15, 17, 18, 19, 20, 21, 23, 24][usize::from(number) - 5])
            }
            Key::Function(_) => return None,
        };
        Some(text.into_bytes())
    }

    /// Pasted text never runs on its own in a program that asks to be told about it. Nothing in it can look like
    /// a key or like the end of the paste.
    pub fn paste(&self, text: &str) -> Vec<u8> {
        let text = text.replace("\r\n", "\n");
        let clean = text.chars().filter(|it| !it.is_control() || matches!(it, '\n' | '\t' | '\r'));
        if self.term.mode().contains(TermMode::BRACKETED_PASTE) {
            format!("\x1b[200~{}\x1b[201~", clean.collect::<String>()).into_bytes()
        } else {
            clean.map(|it| if it == '\n' { '\r' } else { it }).collect::<String>().into_bytes()
        }
    }

    /// Whether the program wants the mouse for itself.
    pub fn wants_mouse(&self) -> bool {
        self.term.mode().intersects(TermMode::MOUSE_MODE)
    }

    /// What the program gets for the mouse. `None` if it did not ask for this.
    pub fn mouse(&self, button: Button, press: Press, column: u16, row: u16, held: Held) -> Option<Vec<u8>> {
        let mode = self.term.mode();
        let wanted = match press {
            Press::Drag => TermMode::MOUSE_DRAG | TermMode::MOUSE_MOTION,
            Press::Down | Press::Up => TermMode::MOUSE_MODE,
        };
        let (column, row) = (column.min(self.columns() - 1) + 1, row.min(self.rows() - 1) + 1);
        if !mode.intersects(wanted) {
            return None;
        }
        let number = match button {
            Button::Left => 0,
            Button::Middle => 1,
            Button::Right => 2,
            Button::WheelUp => 64,
            Button::WheelDown => 65,
        };
        let held = 4 * u8::from(held.shift) + 8 * u8::from(held.alt) + 16 * u8::from(held.control);
        let moved = if press == Press::Drag { 32 } else { 0 };
        if mode.contains(TermMode::SGR_MOUSE) {
            let end = if press == Press::Up { 'm' } else { 'M' };
            return Some(format!("\x1b[<{};{column};{row}{end}", number + held + moved).into_bytes());
        }
        let number = if press == Press::Up { 3 } else { number } + held + moved;
        // The old form has no place for more.
        let place = |it: u16| u8::try_from(it + 32).ok();
        Some(vec![0x1b, b'[', b'M', number + 32, place(column)?, place(row)?])
    }

    /// What the program gets for the wheel, if it does not scroll the view.
    pub fn wheel(&self, lines: i32, column: u16, row: u16, held: Held) -> Option<Vec<u8>> {
        let mode = self.term.mode();
        let count = lines.unsigned_abs() as usize;
        if self.wants_mouse() {
            let button = if lines > 0 { Button::WheelUp } else { Button::WheelDown };
            return self.mouse(button, Press::Down, column, row, held).map(|it| it.repeat(count));
        }
        // Programs that fill the screen have no lines above it, but most of them scroll with the arrow keys.
        let arrows = mode.contains(TermMode::ALT_SCREEN | TermMode::ALTERNATE_SCROLL) && !held.shift;
        let key = if lines > 0 { Key::Up } else { Key::Down };
        arrows.then(|| self.key(key, Held::default()).unwrap_or_default().repeat(count))
    }

    /// What the program gets when the terminal gains or loses the keyboard.
    pub fn focus(&self, focused: bool) -> Option<Vec<u8>> {
        let wanted = self.term.mode().contains(TermMode::FOCUS_IN_OUT);
        wanted.then(|| if focused { b"\x1b[I".to_vec() } else { b"\x1b[O".to_vec() })
    }
}

fn alt(held: Held, text: &str) -> Vec<u8> {
    let before = if held.alt { "\x1b" } else { "" };
    format!("{before}{text}").into_bytes()
}

fn control(letter: char) -> Option<char> {
    Some(match letter.to_ascii_lowercase() {
        it @ 'a'..='z' => char::from(it as u8 - b'a' + 1),
        ' ' | '@' | '2' => '\0',
        '[' | '3' => '\x1b',
        '\\' | '4' => '\x1c',
        ']' | '5' => '\x1d',
        '^' | '6' => '\x1e',
        '_' | '/' | '-' | '7' => '\x1f',
        '?' | '8' => '\x7f',
        _ => return None,
    })
}
