//! What is beside the chat, one at a time: the changes, the files and the terminals of the open thread and
//! its project.

use crucible_diff::Source;
use crucible_kit::{KeepsFocus, Look, counts, icon_button};
use crucible_proto::{TerminalId, TerminalPlace, TurnId};
use crucible_terminal::SCREEN;
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Tx, col, icon, row, spacer, text};

use rune_kit::{Menu, MenuItem};

use crate::app::App;
use crate::terminals::terminal;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Changes,
    Files,
    Context,
    Browser,
    Terminal(TerminalId),
}

impl App {
    pub fn turn_to(&mut self, tab: Tab) {
        self.tab = tab;
        if self.reviewing {
            // Nobody looked after these while something else was shown.
            match tab {
                Tab::Changes => self.look_at_changes(),
                Tab::Files => self.look_at_files(),
                Tab::Context | Tab::Browser | Tab::Terminal(_) => {}
            }
        }
        if tab == Tab::Browser && self.reviewing {
            self.open_browser();
        }
        self.look_at_terminal();
    }

    pub fn show_tab(&mut self, tab: Tab, tx: &mut Tx) {
        if !self.reviewing {
            self.toggle_review();
        }
        self.turn_to(tab);
        if matches!(tab, Tab::Terminal(_)) {
            tx.focus_when_shown(SCREEN, false);
        }
    }

    /// Whether something stands beside the chat.
    pub fn beside(&self) -> bool {
        self.reviewing && self.open.is_some()
    }

    /// Shows what was last beside the chat, or only the chat.
    pub fn toggle_beside(&mut self) {
        self.toggle_review();
        self.turn_to(self.tab);
    }

    /// Only the chat stays. Terminals go on.
    pub fn close_beside(&mut self) {
        self.toggle_review();
        self.look_at_terminal();
    }

    /// Shows the changes, or goes back to only the chat.
    pub fn toggle_changes(&mut self) {
        if !self.reviewing || self.tab == Tab::Changes {
            self.toggle_review();
        }
        self.turn_to(Tab::Changes);
    }

    /// What a turn changed, or the same file among all changes of the thread: an older turn's may be gone by now.
    pub fn show_changes_of(&mut self, turn: TurnId, path: Option<&str>, tx: &mut Tx) {
        if !self.reviewing {
            self.toggle_review();
        }
        self.turn_to(Tab::Changes);
        if let Some(path) = path {
            if self.review.source() != &Source::Thread {
                self.choose_changes(Source::Thread);
            }
            let file = self.review.files().position(|it| it.0 == path);
            if let Some(file) = file {
                self.review.go_to(file, tx);
            }
            return;
        }
        let newest = self.chat.last_turn().is_some_and(|it| it.id == turn);
        let source = if newest { Source::LastTurn } else { Source::Thread };
        if self.review.source() != &source {
            self.choose_changes(source);
        }
    }

    pub fn toggle_files(&mut self) {
        if !self.reviewing || self.tab == Tab::Files {
            self.toggle_review();
        }
        self.turn_to(Tab::Files);
    }
}

/// What can be beside the chat.
fn tabs(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let (texts, theme) = (look.texts, &look.theme);
    let (added, removed) = app.review.totals().unwrap_or_default();
    let changes = tab(look, "changes-tab", texts.changes, app.tab == Tab::Changes)
        .on_press(|app: &mut App, tx: &mut Tx| app.show_tab(Tab::Changes, tx))
        .child(icon(&icons::CODE, size::ICON).color(theme.muted).a11y_hidden())
        .child(text(texts.changes).font(font::UI).color(theme.text))
        .children(counts(look, added, removed));
    let files = tab(look, "files-tab", texts.files_tab, app.tab == Tab::Files)
        .on_press(|app: &mut App, tx: &mut Tx| app.show_tab(Tab::Files, tx))
        .child(icon(&icons::FOLDER, size::ICON).color(theme.muted).a11y_hidden())
        .child(text(texts.files_tab).font(font::UI).color(theme.text));
    let context = tab(look, "context-tab", texts.context, app.tab == Tab::Context)
        .on_press(|app: &mut App, tx: &mut Tx| app.show_tab(Tab::Context, tx))
        .child(icon(&icons::LIST_DETAILS, size::ICON).color(theme.muted).a11y_hidden())
        .child(text(texts.context).font(font::UI).color(theme.text));
    let browser = tab(look, "browser-tab", texts.browser, app.tab == Tab::Browser)
        .on_press(|app: &mut App, tx: &mut Tx| app.show_tab(Tab::Browser, tx))
        .child(icon(&icons::WORLD, size::ICON).color(theme.muted).a11y_hidden())
        .child(text(texts.browser).font(font::UI).color(theme.text));
    let terminals = app.tab_terminals().map(|it| {
        let id = it.id;
        let name = app.terminal_name(id, texts);
        let shared = matches!(it.place, TerminalPlace::Project { .. });
        let mark = if shared { &icons::FOLDER } else { &icons::TERMINAL_2 };
        let close = row()
            .key("close")
            .size(size::TARGET, size::TARGET)
            .center()
            .radius(4.0)
            .hover_fill(theme.line)
            .cursor(Cursor::Pointer)
            .role("button")
            .label(format!("{}: {name}", texts.close))
            .help(texts.close)
            .keeps_focus()
            .child(icon(&icons::X, 12.0).color(theme.muted).a11y_hidden())
            .on_press(move |app: &mut App| app.close_terminal(id));
        let tab = tab(look, &format!("tab-{id}"), &name, app.tab == Tab::Terminal(id));
        let tab = if shared { tab.help(texts.project_terminal) } else { tab };
        tab.pr(2.0)
            .on_press(move |app: &mut App, tx: &mut Tx| app.show_tab(Tab::Terminal(id), tx))
            .child(icon(mark, 14.0).color(theme.muted).a11y_hidden())
            .child(text(name).font(font::UI).color(theme.text).truncate().max_w(160.0))
            .child(close)
    });
    row()
        .key("tabs")
        .w_full()
        .h(look.bar)
        .px(8.0)
        .gap(4.0)
        .center_y()
        .window_drag()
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
                .child(files)
                .child(context)
                .child(browser)
                .children(terminals),
        )
        .child(more(app, look, layer))
        .child(spacer())
        .child(row().key("panels").gap(4.0).center_y().children(crate::header::panels(app, look)))
}

/// Everything a terminal can be opened with.
fn more(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let entry = |name: &str, key: &str, program: Option<String>| {
        MenuItem::new(name.to_owned())
            .key(key.to_owned())
            .on_select_tx(move |app: &mut App, tx: &mut Tx| app.open_terminal(program.clone(), tx))
    };
    let entries = |menu: Menu, agent| {
        app.programs
            .iter()
            .filter(|it| it.agent == agent)
            .fold(menu, |menu, it| menu.item(entry(&it.name, &it.id, Some(it.id.clone()))))
    };
    let menu = Menu::new("new-terminal")
        .label(look.texts.new_terminal)
        .trigger(icon_button(look, &icons::PLUS, look.texts.new_terminal))
        .open_state(&app.adding, |app: &mut App| &mut app.adding)
        .item(entry(look.texts.terminal, "own", None));
    let menu = app.project_place().into_iter().fold(menu, |menu, place| {
        menu.item(
            MenuItem::new(look.texts.project_terminal)
                .key("project")
                .on_select_tx(move |app: &mut App, tx: &mut Tx| app.open_terminal_in(place, None, tx)),
        )
    });
    let menu = if app.can_split() {
        menu.item(
            MenuItem::new(look.texts.split_terminal)
                .key("split")
                .on_select_tx(|app: &mut App, tx: &mut Tx| app.split_terminal(tx)),
        )
    } else {
        menu
    };
    let menu = if app.thread().is_some_and(|it| it.project.is_some()) {
        let actions = app.actions().iter().enumerate().fold(menu.separator(), |menu, (index, action)| {
            let item = MenuItem::new(action.name.clone()).key(format!("action-{index}"));
            menu.item(item.on_select_tx(move |app: &mut App, tx: &mut Tx| app.run_action(index, tx)))
        });
        actions.item(
            MenuItem::new(look.texts.edit_actions)
                .key("edit-actions")
                .on_select_tx(|app: &mut App, tx: &mut Tx| app.edit_own_actions(tx)),
        )
    } else {
        menu
    };
    let menu = if app.programs.iter().any(|it| !it.agent) { menu.separator() } else { menu };
    let menu = entries(menu, false);
    let menu = if app.programs.iter().any(|it| it.agent) { menu.separator() } else { menu };
    entries(menu, true).build(&look.theme.kit, layer)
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
    if !shown {
        return tab.hover_fill(look.theme.raised);
    }
    let key = key.to_owned();
    crucible_kit::raised(look, tab).on_layout_tx(move |app: &mut App, [_, _, width, _], tx: &mut Tx| {
        // Not whenever it moves, because the user may want to see the others.
        if app.tab_seen.replace((app.tab, width)) != Some((app.tab, width)) {
            tx.scroll_into_view(key.clone());
        }
    })
}

/// The tabs, and below them what the chosen one shows.
/// `buttons` is what the window's own buttons take at the right.
pub fn beside(
    app: &App,
    look: &Look,
    buttons: f32,
    changes: impl FnOnce(&mut Vec<El>) -> El,
    layer: &mut Vec<El>,
) -> El {
    let shown = match app.tab {
        Tab::Changes => changes(layer),
        Tab::Files => crate::files::files(app, look, layer),
        Tab::Context => crate::context::context(app, look),
        Tab::Browser => crate::browser::browser(app, look, layer),
        Tab::Terminal(_) => terminal(app, look),
    };
    let tabs = tabs(app, look, layer).pr(crate::header::inset(buttons));
    col().key("beside").w_full().h_full().fill(look.theme.card).child(tabs).child(shown)
}
