//! A terminal in the window. Its program runs in the daemon; this shows its screen and passes on what is typed.

mod draw;
mod keys;
mod lines;
mod view;

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use crucible_proto::TerminalData;
use crucible_term::{Held, Key, Row, Screen};

pub use view::{Access, terminal};

type Send = Box<dyn Fn(TerminalData)>;

/// What the window knows about the terminal it shows.
#[derive(Default)]
pub struct Pane {
    shared: Arc<Shared>,
    send: Option<Send>,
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
    drawn: RefCell<draw::Drawn>,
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

    /// From now on, this reaches the daemon.
    pub fn connect(&mut self, send: impl Fn(TerminalData) + 'static) {
        self.send = Some(Box::new(send));
        if let Some((text, back)) = self.colors {
            self.pass(TerminalData::Colors { text, back });
        }
        if let Some((columns, rows)) = self.room {
            self.pass(TerminalData::Size { columns, rows });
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

    pub fn selected(&self) -> Option<String> {
        self.shared.with(|it| it.selected()).flatten()
    }

    /// What is on the screen, line by line.
    pub fn text(&self) -> String {
        let line = |row: Row| row.runs.into_iter().map(|it| it.text).collect::<String>() + "\n";
        self.shared.with(|it| (0..it.rows()).map(|row| line(it.row(row))).collect()).unwrap_or_default()
    }

    fn paste(&mut self, text: &str) {
        if let Some(bytes) = self.shared.with(|it| it.paste(text)) {
            self.input(bytes);
        }
    }

    fn key(&mut self, key: Key, held: Held) {
        if let Some(bytes) = self.shared.with(|it| it.key(key, held)).flatten() {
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

    fn pass(&self, data: TerminalData) {
        if let Some(send) = &self.send {
            send(data);
        }
    }
}
