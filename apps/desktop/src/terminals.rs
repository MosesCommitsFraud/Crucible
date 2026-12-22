//! The terminals of the open thread and of its project.

use crucible_kit::{Look, Texts, icon_button};
use crucible_proto::{Terminal, TerminalId, TerminalPlace};
use crucible_terminal::{Access, Pane, SCREEN};
use crucible_theme::{font, icons, size};
use rune::{El, Ime, Tx, col, row, spacer, text};
use rune_kit::SplitPane;

use crate::app::App;
use crate::link::News;
use crate::others::Thing;
use crate::tabs::Tab;

const UPPER: &str = "terminal";
const LOWER: &str = "below";
/// Neither of two terminals is less high than this.
const HALF_MIN: f32 = 90.0;
/// Until the first one was drawn.
const ROOM: (u16, u16) = (80, 24);

pub const TERMINAL: Access<App> = Access {
    key: UPPER,
    read: |app| app.pane.as_ref().map(|it| &it.1),
    write: |app| app.pane.as_mut().map(|it| &mut it.1),
    quote: |app, words, tx| app.quote("", &words, tx),
    follow: App::follow_link,
};
const BELOW: Access<App> = Access {
    key: LOWER,
    read: |app| app.below.as_ref().map(|it| &it.1),
    write: |app| app.below.as_mut().map(|it| &mut it.1),
    ..TERMINAL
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

    /// Those that have a tab: all but the lower ones of two.
    pub fn tab_terminals(&self) -> impl DoubleEndedIterator<Item = &Terminal> {
        self.own_terminals().filter(|it| !self.halves.values().any(|lower| *lower == it.id))
    }

    /// What a terminal is called: what its program calls itself, else its place among the tabs.
    pub fn terminal_name(&self, id: TerminalId, texts: &Texts) -> String {
        let title = self.terminals.iter().find(|it| it.id == id).map_or("", |it| &it.title);
        match self.tab_terminals().position(|it| it.id == id) {
            _ if !title.is_empty() => title.to_owned(),
            Some(at) => format!("{} {}", texts.terminal, at + 1),
            None => texts.terminal.to_owned(),
        }
    }

    /// The terminals that are shown, the upper one first and that for signing in last.
    pub fn panes(&mut self) -> impl Iterator<Item = &mut (TerminalId, Pane)> {
        let signing = self.agents.signing.as_mut().and_then(|it| it.pane.as_mut());
        self.pane.iter_mut().chain(&mut self.below).chain(signing)
    }

    pub fn shown_terminal(&self) -> Option<&Terminal> {
        let Tab::Terminal(id) = self.tab else { return None };
        self.own_terminals().find(|it| self.reviewing && it.id == id)
    }

    pub fn terminals_changed(&mut self, terminals: Vec<Terminal>) {
        // Where the closed one was.
        let place = self.tab_terminals().position(|it| Tab::Terminal(it.id) == self.tab);
        self.terminals = terminals;
        self.look_at_signing();
        let known = |id: &TerminalId| self.terminals.iter().any(|it| it.id == *id);
        self.opening = self.opening.filter(|it| !known(it));
        let left = if let Tab::Terminal(id) = self.tab { self.halves.get(&id).copied() } else { None };
        self.halves.retain(|upper, lower| known(upper) && (known(lower) || self.opening == Some(*lower)));
        if self.opening.is_some_and(|it| Tab::Terminal(it) == self.tab) {
            return;
        }
        if let Some(place) = place.filter(|_| self.shown_terminal().is_none()) {
            // The other half of the tab stays where it was.
            let left = left.filter(|it| self.own_terminals().any(|known| known.id == *it));
            let near = || self.tab_terminals().nth(place.saturating_sub(1)).map(|it| it.id);
            let near = left.or_else(near);
            return self.turn_to(near.map_or(Tab::Changes, Tab::Terminal));
        }
        self.look_at_terminal();
    }

    pub fn terminal_failed(&mut self, id: TerminalId) {
        self.opening = self.opening.filter(|it| *it != id);
        self.agents.signing.take_if(|it| it.terminal == id);
        self.halves.retain(|_, lower| *lower != id);
        if self.tab == Tab::Terminal(id) {
            let last = self.tab_terminals().next_back().map(|it| it.id);
            self.turn_to(last.map_or(Tab::Changes, Tab::Terminal));
        }
    }

    fn lower_terminal(&self) -> Option<&Terminal> {
        let lower = self.halves.get(&self.shown_terminal()?.id)?;
        self.own_terminals().find(|it| it.id == *lower)
    }

    /// Follows the terminals that are shown, and only those.
    pub fn look_at_terminal(&mut self) {
        let shown = self.shown_terminal().map(|it| it.id);
        let below = self.lower_terminal().map(|it| it.id);
        let mut known: Vec<_> = self.pane.take().into_iter().chain(self.below.take()).collect();
        let mut follow = |id: TerminalId| match known.iter().position(|it| it.0 == id) {
            Some(at) => known.swap_remove(at),
            None => self.follow_terminal(id),
        };
        let (shown, below) = (shown.map(&mut follow), below.map(&mut follow));
        (self.pane, self.below) = (shown, below);
    }

    /// From now on, what this terminal shows comes in.
    pub fn follow_terminal(&self, id: TerminalId) -> (TerminalId, Pane) {
        let pane = Pane::default();
        if let Some(link) = &self.link {
            let report = link.report();
            link.watch(id, pane.sink(move || report(News::Drawn)));
        }
        (id, pane)
    }

    /// Runs the program with this id in the thread's folder, or the user's own shell.
    pub fn open_terminal(&mut self, program: Option<String>, tx: &mut Tx) {
        if let Some(thread) = self.open {
            self.open_terminal_in(TerminalPlace::Thread { thread }, program, tx);
        }
    }

    pub fn open_terminal_in(&mut self, place: TerminalPlace, program: Option<String>, tx: &mut Tx) {
        self.start_in(place, program, None, tx);
    }

    /// With a program, one of the project's actions or the user's own shell.
    pub fn start_in(
        &mut self,
        place: TerminalPlace,
        program: Option<String>,
        action: Option<String>,
        tx: &mut Tx,
    ) {
        // An action is written for the shell of the system, wherever the project is.
        // The one that was chosen is of this computer.
        let here = Thing::at(place).is_none_or(|it| self.others.homes.of(it).is_none());
        let shell = || (here && action.is_none()).then(|| self.own_shell()).flatten();
        let program = program.or_else(shell);
        let Some(link) = &self.link else { return };
        let id = TerminalId::new();
        let room = self.pane.as_ref().and_then(|it| it.1.room()).unwrap_or(ROOM);
        link.open_terminal(id, place, room, program, action, None);
        self.opening = Some(id);
        self.show_tab(Tab::Terminal(id), tx);
    }

    /// The shell the user chose, while the daemon still knows it. Until it says what there is, it is tried.
    pub fn own_shell(&self) -> Option<String> {
        let known = |id: &String| self.programs.iter().any(|it| !it.agent && it.id == *id);
        self.shell.clone().filter(|id| self.programs.is_empty() || known(id))
    }

    /// Whether there is room for another one in this tab.
    pub fn can_split(&self) -> bool {
        self.link.is_some() && self.shown_terminal().is_some_and(|it| !self.halves.contains_key(&it.id))
    }

    /// Opens another one in the same folder, below the one that is shown.
    pub fn split_terminal(&mut self, tx: &mut Tx) {
        let Some((upper, place)) = self.shown_terminal().map(|it| (it.id, it.place)) else { return };
        let Some(link) = self.link.as_ref().filter(|_| !self.halves.contains_key(&upper)) else { return };
        let id = TerminalId::new();
        let (columns, rows) = self.pane.as_ref().and_then(|it| it.1.room()).unwrap_or(ROOM);
        let here = Thing::at(place).is_none_or(|it| self.others.homes.of(it).is_none());
        let shell = self.own_shell().filter(|_| here);
        link.open_terminal(id, place, (columns, (rows / 2).max(1)), shell, None, None);
        self.halves.insert(upper, id);
        self.opening = Some(id);
        tx.focus_when_shown_in(LOWER, SCREEN, false);
    }

    /// Looks for something in the terminal that has the keyboard, or else in the upper one.
    pub fn find_in_terminal(&mut self, tx: &mut Tx) {
        let lower = self.below.as_mut().filter(|it| it.1.is_focused()).map(|it| (it, LOWER));
        if let Some(((_, pane), key)) = lower.or(self.pane.as_mut().map(|it| (it, UPPER))) {
            pane.find(key, tx);
        }
    }

    pub fn end_terminal(&self, id: TerminalId) {
        if let Some(link) = &self.link {
            link.close_terminal(id);
        }
    }

    /// The terminal of the next tab, or of the one before.
    pub fn step_terminal(&mut self, next: bool, tx: &mut Tx) {
        let Some(shown) = self.shown_terminal().map(|it| it.id) else { return };
        let all: Vec<_> = self.tab_terminals().map(|it| it.id).collect();
        let Some(at) = all.iter().position(|it| *it == shown) else { return };
        let to = if next { at + 1 } else { at + all.len() - 1 } % all.len();
        self.show_tab(Tab::Terminal(all[to]), tx);
    }

    pub fn shows_terminal(&self) -> bool {
        self.beside() && matches!(self.tab, Tab::Terminal(_))
    }

    /// Shows the last terminal or a new one, or goes back to only the chat.
    pub fn toggle_terminal(&mut self, tx: &mut Tx) {
        if self.shows_terminal() {
            self.close_beside();
            return;
        }
        let known = self.tab_terminals().next_back().map(|it| it.id);
        match known {
            Some(id) => self.show_tab(Tab::Terminal(id), tx),
            None => self.open_terminal(None, tx),
        }
    }

    /// What an input method writes, if a terminal has the keyboard.
    pub fn compose(&mut self, ime: &Ime, _: &mut Tx) -> bool {
        let Some((_, pane)) = self.panes().find(|it| it.1.is_focused()) else { return false };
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

/// The terminals that are shown, below the tabs.
pub fn terminal(app: &App, look: &Look) -> El {
    let ended = |it: Option<&Terminal>| it.filter(|it| it.ended).map(|it| it.code);
    let upper = crucible_terminal::terminal(app, look, TERMINAL, ended(app.shown_terminal()));
    let Some(known) = app.lower_terminal() else { return upper };
    let (id, texts) = (known.id, look.texts);
    let name = if known.title.is_empty() { texts.terminal } else { &known.title };
    let head = row()
        .key("head")
        .w_full()
        .pl(18.0)
        .pr(8.0)
        .pt(4.0)
        .gap(8.0)
        .center_y()
        .min_h(size::ROW)
        .child(text(name.to_owned()).font(font::UI).color(look.theme.muted).truncate())
        .child(spacer())
        .child(
            icon_button(look, &icons::X, texts.close)
                .key("close")
                .on_press(move |app: &mut App| app.close_terminal(id)),
        );
    let lower = crucible_terminal::terminal(app, look, BELOW, ended(Some(known)));
    let lower = col().key("lower").w_full().h_full().child(head).child(lower);
    let both = SplitPane::vertical(app.half, upper.h_full(), lower)
        .key("halves")
        .min_sizes(HALF_MIN, HALF_MIN)
        .divider_color(look.theme.line)
        .label(texts.resize)
        .on_change(|app: &mut App, ratio| app.half = ratio)
        .on_double_press(|app: &mut App| app.half = 0.5)
        .build(&look.theme.kit);
    col().key("both").w_full().grow(1.0).min_h(0.0).child(both)
}
