//! The terminals of the open thread, as tabs next to its changes.

use crucible_kit::{Look, counts, icon_button};
use crucible_proto::{Terminal, TerminalId, TerminalPlace};
use crucible_terminal::Pane;
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Ime, Tx, col, icon, row, spacer, text};

use crate::app::App;
use crate::link::News;

const SCREEN: &str = "screen";
/// Until the first one was drawn.
const ROOM: (u16, u16) = (80, 24);

const TERMINAL: crucible_terminal::Access<App> = crucible_terminal::Access {
    read: |app| app.pane.as_ref().map(|it| &it.1),
    write: |app| app.pane.as_mut().map(|it| &mut it.1),
    quote: App::quote,
};

impl App {
    /// Those of the open thread, in the order they were opened.
    fn own_terminals(&self) -> impl DoubleEndedIterator<Item = &Terminal> {
        let place = self.open.map(|thread| TerminalPlace::Thread { thread });
        self.terminals.iter().filter(move |it| Some(it.place) == place)
    }

    pub fn shown_terminal(&self) -> Option<&Terminal> {
        let id = self.tab.filter(|_| self.reviewing)?;
        self.own_terminals().find(|it| it.id == id)
    }

    pub fn terminals_changed(&mut self, terminals: Vec<Terminal>) {
        // Where the closed one was.
        let place = self.own_terminals().position(|it| Some(it.id) == self.tab);
        self.terminals = terminals;
        if self.opening == self.tab && self.tab.is_some() && self.shown_terminal().is_none() {
            return;
        }
        self.opening = None;
        if let Some(place) = place.filter(|_| self.shown_terminal().is_none()) {
            let near = self.own_terminals().nth(place.saturating_sub(1)).map(|it| it.id);
            return self.turn_to(near);
        }
        self.look_at_terminal();
    }

    pub fn terminal_failed(&mut self, id: TerminalId) {
        self.opening = self.opening.filter(|it| *it != id);
        if self.tab == Some(id) {
            let last = self.own_terminals().next_back().map(|it| it.id);
            self.turn_to(last);
        }
    }

    /// `None` is the changes, which nobody looked after while a terminal was shown.
    fn turn_to(&mut self, tab: Option<TerminalId>) {
        self.tab = tab;
        if tab.is_none() && self.reviewing {
            self.look_at_changes();
        }
        self.look_at_terminal();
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

    pub fn open_terminal(&mut self, tx: &mut Tx) {
        let (Some(thread), Some(link)) = (self.open, &self.link) else { return };
        let id = TerminalId::new();
        let room = self.pane.as_ref().and_then(|it| it.1.room()).unwrap_or(ROOM);
        link.open_terminal(id, TerminalPlace::Thread { thread }, room);
        self.opening = Some(id);
        self.show_tab(Some(id), tx);
    }

    pub fn close_terminal(&self, id: TerminalId) {
        if let Some(link) = &self.link {
            link.close_terminal(id);
        }
    }

    /// `None` is the changes.
    pub fn show_tab(&mut self, tab: Option<TerminalId>, tx: &mut Tx) {
        if !self.reviewing {
            self.toggle_review();
        }
        self.turn_to(tab);
        if tab.is_some() {
            tx.focus_when_shown(SCREEN, false);
        }
    }

    /// Shows the last terminal or a new one, or goes back to only the chat.
    pub fn toggle_terminal(&mut self, tx: &mut Tx) {
        if self.reviewing && self.tab.is_some() {
            self.close_beside();
            return;
        }
        let known = self.own_terminals().next_back().map(|it| it.id);
        match known {
            Some(id) => self.show_tab(Some(id), tx),
            None => self.open_terminal(tx),
        }
    }

    /// Only the chat stays. Terminals go on.
    pub fn close_beside(&mut self) {
        self.toggle_review();
        self.look_at_terminal();
    }

    /// Shows the changes, or goes back to only the chat.
    pub fn toggle_changes(&mut self) {
        if !self.reviewing || self.tab.is_none() {
            self.toggle_review();
        }
        self.turn_to(None);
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

    /// Puts something from a terminal into the message that is being written.
    fn quote(&mut self, words: String, tx: &mut Tx) {
        let draft = self.draft().text.clone();
        let before =
            if draft.trim().is_empty() { String::new() } else { format!("{}\n\n", draft.trim_end()) };
        // Longer than any fence in it.
        let longest = words.split(|it| it != '`').map(str::len).max().unwrap_or_default();
        let fence = "`".repeat(longest.max(2) + 1);
        let all = format!("{before}{fence}\n{}\n{fence}\n\n", words.trim_end());
        *self.draft_mut() = rune::TextEdit::new(all);
        tx.focus_when_shown("input", false);
    }
}

/// The terminal that is shown, below the tabs.
pub fn terminal(app: &App, look: &Look) -> El {
    let ended = app.shown_terminal().filter(|it| it.ended).map(|it| it.code);
    crucible_terminal::terminal(app, look, TERMINAL, ended)
}

/// What can be beside the chat.
pub fn tabs(app: &App, look: &Look) -> El {
    let (texts, theme) = (look.texts, &look.theme);
    let (added, removed) = app.review.totals().unwrap_or_default();
    let changes = tab(look, "changes-tab", texts.changes, app.tab.is_none())
        .on_press(|app: &mut App, tx: &mut Tx| app.show_tab(None, tx))
        .child(text(texts.changes).font(font::UI).color(theme.text))
        .children(counts(look, added, removed));
    let terminals = app.own_terminals().enumerate().map(|(at, it)| {
        let id = it.id;
        let name =
            if it.title.is_empty() { format!("{} {}", texts.terminal, at + 1) } else { it.title.clone() };
        let close = row()
            .key("close")
            .size(18.0, 18.0)
            .center()
            .radius(4.0)
            .hover_fill(theme.line)
            .cursor(Cursor::Pointer)
            .role("button")
            .label(format!("{}: {name}", texts.close))
            .help(texts.close)
            .focusable(true)
            .child(icon(&icons::X, 12.0).color(theme.muted).a11y_hidden())
            .on_press(move |app: &mut App| app.close_terminal(id));
        tab(look, &format!("tab-{id}"), &name, app.tab == Some(id))
            .pr(5.0)
            .on_press(move |app: &mut App, tx: &mut Tx| app.show_tab(Some(id), tx))
            .child(icon(&icons::TERMINAL_2, 14.0).color(theme.muted).a11y_hidden())
            .child(text(name).font(font::UI).color(theme.text).truncate().max_w(160.0))
            .child(close)
    });
    row()
        .key("tabs")
        .w_full()
        .h(size::HEADER)
        .px(8.0)
        .gap(4.0)
        .center_y()
        .window_drag()
        .border_sides([0.0, 0.0, 1.0, 0.0], theme.line)
        .child(
            row()
                .key("list")
                .shrink()
                .min_w(0.0)
                .gap(4.0)
                .center_y()
                .scroll_x()
                .role("tablist")
                .child(changes)
                .children(terminals),
        )
        .child(
            icon_button(look, &icons::PLUS, texts.new_terminal)
                .key("new-terminal")
                .on_press(App::open_terminal),
        )
        .child(spacer())
        .child(icon_button(look, &icons::X, texts.close).key("close").on_press(App::close_beside))
}

fn tab(look: &Look, key: &str, label: &str, shown: bool) -> El {
    let tab = row()
        .key(key.to_owned())
        .h(size::ROW)
        .px(10.0)
        .gap(6.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .cursor(Cursor::Pointer)
        .role("tab")
        .label(label.to_owned())
        .a11y_selected(shown)
        .focusable(true);
    if shown { tab.fill(look.theme.raised) } else { tab.hover_fill(look.theme.raised) }
}

/// Below the tabs.
pub fn beside(app: &App, look: &Look, changes: impl FnOnce() -> El) -> El {
    let shown = if app.tab.is_some() { terminal(app, look) } else { changes() };
    col().key("beside").w_full().h_full().fill(look.theme.card).child(tabs(app, look)).child(shown)
}
