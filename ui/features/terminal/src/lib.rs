//! A terminal in the window. Its program runs in the daemon; this shows its screen and passes on what is typed.

mod draw;
mod find;
mod glide;
mod keys;
mod lines;
mod menu;
mod view;

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use crucible_kit::{Link, link_at};
use crucible_proto::TerminalData;
use crucible_term::{Held, Key, Part, Row, Screen};

use rune::{PointerPress, TextEdit};

pub use menu::menu;
pub use view::{Access, SCREEN, still, terminal};

type Send = Box<dyn Fn(TerminalData)>;

/// What the window knows about the terminal it shows.
#[derive(Default)]
pub struct Pane {
    shared: Arc<Shared>,
    send: Option<Send>,
    /// What was typed before there was a connection.
    early: Vec<Vec<u8>>,
    /// What is typed once it is known how much room there is.
    first: Vec<String>,
    /// Columns and rows there is room for.
    room: Option<(u16, u16)>,
    colors: Option<([u8; 3], [u8; 3])>,
    focused: bool,
    /// What an input method is putting together.
    composing: String,
    /// The part of a line the wheel has moved already.
    wheel: f32,
    /// The button that is held down for the program.
    pressed: bool,
    /// The place under the pointer.
    pointed: Option<(u16, u16)>,
    /// Whether the key is held that makes links of what is mentioned.
    linking: bool,
    /// The button that is held down followed a link.
    followed: bool,
    /// The link the button went down on, and where, until the pointer leaves that place.
    pressing: Option<((u16, u16), Link)>,
    /// What the user looks for.
    finding: Option<TextEdit>,
    /// Where the menu is open.
    menu: Option<PointerPress>,
    /// Where the button was last that is held down to select.
    held: Option<(u16, u16, bool)>,
    /// Beyond which edge that is, and how far, in lines. Down if positive.
    pulling: f32,
    /// When the next line comes in for it.
    pulled: f64,
    drawn: RefCell<draw::Drawn>,
    glide: RefCell<glide::Glide>,
}

#[derive(Default)]
struct Shared {
    screen: Mutex<Option<Screen>>,
    /// The window knows that there is something new.
    told: AtomicBool,
}

impl Shared {
    fn with<T>(&self, f: impl FnOnce(&mut Screen) -> T) -> Option<T> {
        self.screen.lock().unwrap_or_else(PoisonError::into_inner).as_mut().map(f)
    }

    fn take(&self, data: TerminalData) {
        match data {
            TerminalData::Start { columns, rows, output } => {
                let mut screen = Screen::new(columns, rows);
                screen.feed(&output);
                *self.screen.lock().unwrap_or_else(PoisonError::into_inner) = Some(screen);
            }
            // The daemon's screen gives the answers.
            TerminalData::Bytes(output) => drop(self.with(|it| it.feed(&output))),
            TerminalData::Size { columns, rows } => drop(self.with(|it| it.resize(columns, rows))),
            TerminalData::Colors { .. } => {}
        }
    }
}

/// Before the screen is here, keys mean what they do for a program that has just begun.
fn blank() -> Screen {
    Screen::new(80, 24)
}

impl Pane {
    /// Takes what the daemon sends, on any thread. `wake` is called when the window should draw again, and then
    /// not before it did.
    pub fn sink(
        &self,
        wake: impl Fn() + std::marker::Send + 'static,
    ) -> impl FnMut(TerminalData) + std::marker::Send + 'static {
        let shared = self.shared.clone();
        move |data| {
            shared.take(data);
            if !shared.told.swap(true, Ordering::AcqRel) {
                wake();
            }
        }
    }

    /// A screen of this size that shows `output`, without a program behind it.
    pub fn shown(columns: u16, rows: u16, output: &str) -> Self {
        let pane = Self::default();
        pane.shared.take(TerminalData::Start { columns, rows, output: output.into() });
        pane
    }

    /// From now on, this reaches the daemon.
    pub fn connect(&mut self, send: impl Fn(TerminalData) + 'static) {
        self.send = Some(Box::new(send));
        if let Some((text, back)) = self.colors {
            self.pass(TerminalData::Colors { text, back });
        }
        if let Some((columns, rows)) = self.room {
            self.pass(TerminalData::Size { columns, rows });
        }
        for bytes in std::mem::take(&mut self.early) {
            self.pass(TerminalData::Bytes(bytes));
        }
    }

    pub fn room(&self) -> Option<(u16, u16)> {
        self.room
    }

    pub fn is_focused(&self) -> bool {
        self.focused
    }

    /// What an input method is putting together, or empty.
    pub fn compose(&mut self, text: &str) {
        text.clone_into(&mut self.composing);
    }

    pub fn write(&mut self, text: &str) {
        self.composing.clear();
        self.input(text.as_bytes().to_owned());
    }

    /// The same as soon as the size of the terminal is known. A shell writes its line anew when that changes, which
    /// can take away what a command has said by then.
    pub fn write_when_sized(&mut self, text: &str) {
        match self.room {
            Some(_) => self.write(text),
            None => self.first.push(text.to_owned()),
        }
    }

    pub fn selected(&self) -> Option<String> {
        self.shared.with(|it| it.selected()).flatten()
    }

    /// Whether the command key is held, or Control where there is none.
    pub fn link_with(&mut self, held: bool) {
        self.linking = held;
    }

    /// Where the link stands that a press on the pointer's place would follow.
    fn over(&self) -> Vec<Part> {
        // A program that wants the mouse gets it, unless the key says otherwise.
        let open = self.linking || self.shared.with(|it| it.wants_mouse()) != Some(true);
        let link = self.pointed.filter(|_| open).and_then(|it| self.link(it));
        link.map(|it| it.0).unwrap_or_default()
    }

    /// A file or an address that is mentioned in this place, and where it stands.
    fn link(&self, (column, row): (u16, u16)) -> Option<(Vec<Part>, Link)> {
        self.shared.with(|it| it.find_at(column, row, link_at)).flatten()
    }

    /// What is on the screen, line by line.
    pub fn text(&self) -> String {
        let line = |row: Row| row.runs.into_iter().map(|it| it.text).collect::<String>() + "\n";
        self.shared.with(|it| (0..it.rows()).map(|row| line(it.row(row))).collect()).unwrap_or_default()
    }

    fn paste(&mut self, text: &str) {
        let bytes = self.shared.with(|it| it.paste(text)).unwrap_or_else(|| blank().paste(text));
        self.input(bytes);
    }

    fn key(&mut self, key: Key, held: Held) {
        if let Some(bytes) =
            self.shared.with(|it| it.key(key, held)).unwrap_or_else(|| blank().key(key, held))
        {
            self.input(bytes);
        }
    }

    /// The end comes back into view, because that is where it goes.
    fn input(&mut self, bytes: Vec<u8>) {
        self.shared.with(|it| {
            it.select_nothing();
            it.scroll_to_end();
        });
        self.pass(TerminalData::Bytes(bytes));
    }

    fn fit(&mut self, columns: u16, rows: u16) {
        if self.room != Some((columns, rows)) {
            self.room = Some((columns, rows));
            self.pass(TerminalData::Size { columns, rows });
            for text in std::mem::take(&mut self.first) {
                self.write(&text);
            }
        }
    }

    fn paint(&mut self, text: [u8; 3], back: [u8; 3]) {
        if self.colors != Some((text, back)) {
            self.colors = Some((text, back));
            self.pass(TerminalData::Colors { text, back });
        }
    }

    fn focus(&mut self, focused: bool) {
        self.focused = focused;
        self.composing.clear();
        if let Some(bytes) = self.shared.with(|it| it.focus(focused)).flatten() {
            self.pass(TerminalData::Bytes(bytes));
        }
    }

    fn pass(&mut self, data: TerminalData) {
        match (&self.send, data) {
            (Some(send), data) => send(data),
            (None, TerminalData::Bytes(bytes)) => self.early.push(bytes),
            // What is known then is said with the connection.
            (None, _) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::*;

    #[test]
    fn what_is_typed_before_the_connection_arrives_with_it() {
        let mut pane = Pane::default();
        pane.write("echo one");
        pane.key(Key::Enter, Held::default());
        pane.fit(90, 30);
        let sent = Rc::new(RefCell::new(Vec::new()));
        let log = sent.clone();
        pane.connect(move |data| log.borrow_mut().push(data));
        let typed = [TerminalData::Bytes(b"echo one".to_vec()), TerminalData::Bytes(b"\r".to_vec())];
        let [first, second] = typed;
        assert_eq!(*sent.borrow(), [TerminalData::Size { columns: 90, rows: 30 }, first, second]);
        pane.connect(|data| assert!(!matches!(data, TerminalData::Bytes(_)), "not twice"));
    }

    #[test]
    fn a_command_waits_for_the_size() {
        let mut pane = Pane::default();
        let sent = Rc::new(RefCell::new(Vec::new()));
        let log = sent.clone();
        pane.connect(move |data| log.borrow_mut().push(data));
        pane.write_when_sized("one");
        assert!(sent.borrow().is_empty());
        pane.fit(90, 30);
        pane.fit(100, 30);
        let size = |columns| TerminalData::Size { columns, rows: 30 };
        assert_eq!(*sent.borrow(), [size(90), TerminalData::Bytes(b"one".to_vec()), size(100)]);
    }
}
