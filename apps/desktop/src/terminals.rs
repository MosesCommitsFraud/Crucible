//! The terminals of the open thread and of its project.

use crucible_kit::Look;
use crucible_proto::{Terminal, TerminalId, TerminalPlace};
use crucible_terminal::Pane;
use rune::{El, Ime, Tx};

use crate::app::App;
use crate::link::News;
use crate::tabs::Tab;

pub const SCREEN: &str = "screen";
/// Until the first one was drawn.
const ROOM: (u16, u16) = (80, 24);

const TERMINAL: crucible_terminal::Access<App> = crucible_terminal::Access {
    read: |app| app.pane.as_ref().map(|it| &it.1),
    write: |app| app.pane.as_mut().map(|it| &mut it.1),
    quote: |app, words, tx| app.quote("", &words, tx),
    follow: App::follow_link,
};

impl App {
    /// Where a terminal for all threads of the open one's project is.
    pub fn project_place(&self) -> Option<TerminalPlace> {
        let project = self.thread()?.project.filter(|it| self.state.projects.contains_key(it))?;
        Some(TerminalPlace::Project { project })
    }

    /// Those of the project and then those of the open thread, in the order they were opened.
    pub fn own_terminals(&self) -> impl DoubleEndedIterator<Item = &Terminal> {
        let within =
            |place: Option<TerminalPlace>| self.terminals.iter().filter(move |it| Some(it.place) == place);
        within(self.project_place()).chain(within(self.open.map(|thread| TerminalPlace::Thread { thread })))
    }

    pub fn shown_terminal(&self) -> Option<&Terminal> {
        let Tab::Terminal(id) = self.tab else { return None };
        self.own_terminals().find(|it| self.reviewing && it.id == id)
    }

    pub fn terminals_changed(&mut self, terminals: Vec<Terminal>) {
        // Where the closed one was.
        let place = self.own_terminals().position(|it| Tab::Terminal(it.id) == self.tab);
        self.terminals = terminals;
        if self.opening.is_some_and(|it| Tab::Terminal(it) == self.tab) && self.shown_terminal().is_none() {
            return;
        }
        self.opening = None;
        if let Some(place) = place.filter(|_| self.shown_terminal().is_none()) {
            let near = self.own_terminals().nth(place.saturating_sub(1)).map(|it| it.id);
            return self.turn_to(near.map_or(Tab::Changes, Tab::Terminal));
        }
        self.look_at_terminal();
    }

    pub fn terminal_failed(&mut self, id: TerminalId) {
        self.opening = self.opening.filter(|it| *it != id);
        if self.tab == Tab::Terminal(id) {
            let last = self.own_terminals().next_back().map(|it| it.id);
            self.turn_to(last.map_or(Tab::Changes, Tab::Terminal));
        }
    }

    /// Follows the terminal that is shown, and only that one.
    pub fn look_at_terminal(&mut self) {
        let shown = self.shown_terminal().map(|it| it.id);
        if self.pane.as_ref().map(|it| it.0) == shown {
            return;
        }
        self.pane = shown.map(|id| {
            let pane = Pane::default();
            if let Some(link) = &self.link {
                let report = link.report();
                link.watch(id, pane.sink(move || report(News::Drawn)));
            }
            (id, pane)
        });
    }

    /// Runs the program with this id in the thread's folder, or the user's own shell.
    pub fn open_terminal(&mut self, program: Option<String>, tx: &mut Tx) {
        if let Some(thread) = self.open {
            self.open_terminal_in(TerminalPlace::Thread { thread }, program, tx);
        }
    }

    pub fn open_terminal_in(&mut self, place: TerminalPlace, program: Option<String>, tx: &mut Tx) {
        let Some(link) = &self.link else { return };
        let id = TerminalId::new();
        let room = self.pane.as_ref().and_then(|it| it.1.room()).unwrap_or(ROOM);
        link.open_terminal(id, place, room, program);
        self.opening = Some(id);
        self.show_tab(Tab::Terminal(id), tx);
    }

    pub fn close_terminal(&self, id: TerminalId) {
        if let Some(link) = &self.link {
            link.close_terminal(id);
        }
    }

    /// Shows the last terminal or a new one, or goes back to only the chat.
    pub fn toggle_terminal(&mut self, tx: &mut Tx) {
        if self.reviewing && matches!(self.tab, Tab::Terminal(_)) {
            self.close_beside();
            return;
        }
        let known = self.own_terminals().next_back().map(|it| it.id);
        match known {
            Some(id) => self.show_tab(Tab::Terminal(id), tx),
            None => self.open_terminal(None, tx),
        }
    }

    /// What an input method writes, if a terminal has the keyboard.
    pub fn compose(&mut self, ime: &Ime, _: &mut Tx) -> bool {
        let Some((_, pane)) = self.pane.as_mut().filter(|it| it.1.is_focused()) else { return false };
        match ime {
            Ime::Commit(words) => pane.write(words),
            Ime::Preedit(words, ..) => pane.compose(words),
            _ => return false,
        }
        true
    }

    /// Puts something from a terminal or a file into the message that is being written, after this heading.
    pub fn quote(&mut self, heading: &str, words: &str, tx: &mut Tx) {
        let draft = self.draft().text.clone();
        let before =
            if draft.trim().is_empty() { String::new() } else { format!("{}\n\n", draft.trim_end()) };
        // Longer than any fence in it.
        let longest = words.split(|it| it != '`').map(str::len).max().unwrap_or_default();
        let fence = "`".repeat(longest.max(2) + 1);
        let all = format!("{before}{heading}{fence}\n{}\n{fence}\n\n", words.trim_end());
        *self.draft_mut() = rune::TextEdit::new(all);
        // Other fields have the same key.
        tx.focus_when_shown_in("composer", "input", false);
    }
}

/// The terminal that is shown, below the tabs.
pub fn terminal(app: &App, look: &Look) -> El {
    let ended = app.shown_terminal().filter(|it| it.ended).map(|it| it.code);
    crucible_terminal::terminal(app, look, TERMINAL, ended)
}
