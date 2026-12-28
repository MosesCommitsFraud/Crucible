//! The row above the chat: which project and thread are open, and what can be shown around the chat.

use std::cell::Cell;

use crucible_kit::{Button, KeepsFocus, Look};
use crucible_proto::{Project, Thread, ThreadId, Time};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Icon, IntoPressHandler, PointerPress, TextEdit, Tx, icon, row, spacer, text};
use rune_kit::TextInput;

use crate::app::App;
use crate::emblem::emblem;
use crate::shortcuts::Shortcut;
use crate::way::Board;
use crate::{first, info, pull_list, sidebar, start};

/// The field for another title.
const TITLE: &str = "title-field";
/// Between two parts of the way to the thread, and between the filters of a page.
const NEAR: f32 = 6.0;
const GAP: f32 = 12.0;
/// How far the buttons stay from what is beside the chat.
const INSET: f32 = 12.0;
/// The second press of a double click comes within this.
const TWICE: Time = 500;

#[derive(Default)]
pub struct Head {
    /// The thread that gets another title here, and not in the list.
    renaming: Option<(ThreadId, TextEdit)>,
    /// The menu of the open thread was opened from here.
    pub menu: bool,
    /// When a press on the title opened it.
    pressed: Option<Time>,
    /// Where the title stands in the window.
    title: Cell<[f32; 4]>,
}

impl App {
    fn open_menu_here(&mut self, thread: ThreadId, at: PointerPress) {
        self.list.menu = Some((thread, at));
        (self.head.menu, self.head.pressed) = (true, None);
    }

    /// The title becomes a field: here if the menu was opened here, and in the list otherwise.
    pub fn rename_where_asked(&mut self, thread: ThreadId, tx: &mut Tx) {
        if !self.head.menu || self.open != Some(thread) {
            return self.rename_in_sidebar(thread, tx);
        }
        let Some(thread) = self.thread() else { return };
        self.head.renaming = Some((thread.id, TextEdit::new(&thread.title)));
        tx.focus_when_shown(TITLE, tx.focus_visible());
    }

    /// The menu of a thread closes. It lies above everything, so it is what takes the second press of a double click
    /// on the title.
    pub fn leave_thread_menu(&mut self, tx: &mut Tx) {
        let twice = self.head.pressed.is_some_and(|it| (self.clock)().saturating_sub(it) < TWICE);
        if let Some((thread, _)) = self.list.menu.filter(|_| twice) {
            self.rename_where_asked(thread, tx);
        }
        self.close_menu();
    }

    fn rename_here(&mut self) {
        if let Some((thread, title)) = self.head.renaming.take() {
            self.rename_to(thread, &title.text);
        }
    }

    /// Another thread is opened.
    pub fn leave_head(&mut self) {
        (self.head.renaming, self.head.menu) = (None, false);
    }
}

/// `lights` and `buttons` is what the window's own buttons take at the left and at the right.
pub fn header(app: &App, look: &Look, lights: f32, buttons: f32, layer: &mut Vec<El>) -> El {
    let start = if sidebar::shown(app) { 20.0 } else { sidebar::signs(app, lights) };
    // Beside the chat stands the panel then, with all buttons and those of the window, so that each keeps its place.
    let beside = app.beside();
    let end = if beside || app.beside_list().is_some() { INSET } else { inset(buttons) };
    let line = row()
        .key("header")
        .w_full()
        .h(look.bar)
        .pl(start)
        .pr(end)
        .gap(if app.board.is_some() { GAP } else { NEAR })
        .center_y()
        .window_drag()
        .children(way(app, look, layer))
        .child(spacer())
        .children(pull_list::at_end(app, look));
    let line = match (app.thread().map(|it| it.id), app.project()) {
        (Some(id), _) => line.on_secondary_press(move |app: &mut App, at, _| app.open_menu_here(id, at)),
        (None, Some(id)) if starts(app) => {
            line.on_secondary_press(move |app: &mut App, at, _| app.list.project_menu = Some((id, at)))
        }
        _ => line,
    };
    if app.open.is_none() && !starts(app) {
        return line;
    }
    if beside {
        return line;
    }
    let details = details(app, look, layer);
    line.child(row().key("panels").gap(4.0).center_y().child(details).children(panels(app, look)))
}

/// How far the last button stays from the edge of the window.
pub fn inset(buttons: f32) -> f32 {
    buttons + INSET + 1.0
}

/// Whether a new thread is written, and no page of something else is open.
pub fn starts(app: &App) -> bool {
    app.open.is_none()
        && app.board.is_none()
        && app.listed.is_none()
        && app.stand.viewing.is_none()
        && !start::shown(app)
        && !first::shown(app)
}

/// The signs of the project and of the thread that gave the task, and the thread itself.
fn way(app: &App, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let texts = look.texts;
    match app.board {
        Some(Board::Settled) => return vec![name("title", texts.settled_threads, look)],
        Some(Board::Reviews) => return vec![name("title", texts.reviews, look)],
        Some(Board::Pulls) => {
            let title = name("title", texts.pull_requests, look);
            let filters = pull_list::above(app, look, layer);
            return joined(std::iter::once(title).chain(filters).collect(), look);
        }
        Some(Board::Issues) => return vec![name("title", texts.issues, look)],
        Some(Board::Inbox) => return vec![name("title", texts.inbox, look)],
        None => {}
    }
    let project = app.in_front().filter(|_| app.open.is_some() || starts(app));
    let project = project.and_then(|it| app.state.projects.get(&it));
    let mut parts: Vec<El> = project.map(|it| place(app, it, look)).into_iter().collect();
    match app.thread() {
        Some(thread) => {
            let parent = app.tasks.get(&thread.id).and_then(|it| app.state.threads.get(it));
            parts.extend(parent.map(|it| above(it, look)));
            parts.push(title(app, thread, look));
        }
        None if starts(app) => parts.push(name("title", texts.new_thread, look)),
        None => {}
    }
    parts
}

fn joined(parts: Vec<El>, look: &Look) -> Vec<El> {
    let count = parts.len();
    let parts = parts.into_iter().enumerate();
    parts.flat_map(|(at, part)| [Some(part), (at + 1 < count).then(|| slash(at, look))]).flatten().collect()
}

fn slash(at: usize, look: &Look) -> El {
    let color = look.theme.t.muted_foreground;
    text("/").key(format!("then-{at}")).font(font::UI).color(color).a11y_hidden()
}

fn name(key: &str, said: &str, look: &Look) -> El {
    let said = text(said.to_owned()).key(key.to_owned()).font(font::UI_MEDIUM);
    said.color(look.theme.t.foreground).truncate().shrink()
}

/// Something on the way that leads somewhere, lit under the pointer.
fn link(key: &str, said: String, look: &Look) -> El {
    row()
        .key(key.to_owned())
        .h(size::TARGET)
        .min_w(size::TARGET)
        .shrink()
        .gap(6.0)
        .center_y()
        .radius(size::SMALL_RADIUS)
        .hover_group()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(said.clone())
        .help(said)
        .keeps_focus()
        .focus_ring(2.0, 0.0, look.focus)
}

/// The project, which leads to a new thread in it.
fn place(app: &App, project: &Project, look: &Look) -> El {
    let id = project.id;
    link("place", look.texts.new_thread_in.replacen("{}", &project.name, 1), look)
        .justify_center()
        .child(emblem(app, project, look, 16.0))
        .on_press(move |app: &mut App, tx: &mut Tx| {
            app.new_thread(Some(id));
            app.write(tx);
        })
}

/// The thread this one got its task from.
fn above(thread: &Thread, look: &Look) -> El {
    let title = sidebar::title_of(thread, look);
    let (id, said) = (thread.id, look.texts.open_parent.replacen("{}", title, 1));
    let sign = icon(&icons::CORNER_LEFT_UP, 16.0).color(look.theme.t.muted_foreground);
    let sign = sign.group_color(look.theme.t.foreground).a11y_hidden();
    link("above", said, look).justify_center().child(sign).on_press(move |app: &mut App| app.go_to(id))
}

/// The title, which opens the menu of the thread, or the field for another one.
fn title(app: &App, thread: &Thread, look: &Look) -> El {
    let t = &look.theme.t;
    if let Some((_, title)) = app.head.renaming.as_ref().filter(|it| it.0 == thread.id) {
        return field(title, look);
    }
    let (id, said) = (thread.id, crate::aside::title(app, thread, look));
    row()
        .key("actions")
        .h(size::TARGET)
        .shrink()
        .gap(4.0)
        .center_y()
        .radius(size::SMALL_RADIUS)
        .hover_group()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(look.texts.thread_actions.replacen("{}", said, 1))
        .help(said.to_owned())
        .keeps_focus()
        .focus_ring(2.0, 0.0, look.focus)
        .on_layout_tx(|app: &mut App, at, tx: &mut Tx| {
            app.head.title.set(at);
            tx.live_only();
        })
        .child(name("title", said, look).a11y_hidden())
        .child(
            icon(&icons::CHEVRON_DOWN, 14.0)
                .key("more")
                .color(t.muted_foreground)
                .group_opacity(0.0, 1.0)
                .a11y_hidden(),
        )
        .on_press(move |app: &mut App| {
            let [x, y, _, high] = app.head.title.get();
            app.open_menu_here(id, PointerPress { x, y: y + high + 1.0 });
            app.head.pressed = Some((app.clock)());
        })
}

fn field(title: &TextEdit, look: &Look) -> El {
    let field = TextInput::new(title)
        .plain()
        .label(look.texts.thread_title)
        .text_style(font::UI_MEDIUM)
        .height(22.0)
        .width(None)
        .select_all_on_focus(true)
        .on_edit(|app: &mut App| match &mut app.head.renaming {
            Some((_, title)) => title,
            None => &mut app.list.search,
        })
        .on_submit(|app: &mut App, _| app.rename_here())
        .on_focus_change(|app: &mut App, inside, _| {
            if !inside {
                app.rename_here();
            }
        })
        .build(&look.theme.kit)
        .key(TITLE)
        .ml(-8.0);
    row()
        .key("rename")
        .h(22.0)
        .grow(1000.0)
        .min_w(40.0)
        .center_y()
        .radius(size::SMALL_RADIUS)
        .border(1.0, look.focus)
        .clip_rounded(size::SMALL_RADIUS)
        .child(field)
        .on_escape(|app: &mut App, _| app.head.renaming = None)
}

/// A button that stays pressed while what it stands for is shown.
pub struct Panel<'a> {
    pub glyph: &'static Icon,
    pub said: &'a str,
    pub help: &'a str,
    pub shortcut: Shortcut,
    /// Whether it is shown, or nothing where it cannot be.
    pub on: Option<bool>,
}

impl Panel<'_> {
    pub fn build<M>(self, app: &App, look: &Look, act: impl IntoPressHandler<M>) -> El {
        let help = match app.shortcuts.said(self.shortcut, look.texts) {
            Some(keys) => format!("{} ({keys})", self.help),
            None => self.help.to_owned(),
        };
        let t = &look.theme.t;
        let ink = if self.on.is_some() { t.foreground.alpha(0.8) } else { t.muted_foreground };
        let on = self.on.unwrap_or_default();
        Button::sign(self.glyph, self.said)
            .help(&help)
            .enabled(self.on.is_some())
            .on(on)
            .ink(ink)
            .build(look, act)
            .a11y_selected(on)
    }
}

/// Shows what there is to know about the thread, beside the chat or in a menu.
pub fn details(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let fits = app.roomy.get();
    let shown = if fits { info::shown(app) } else { app.info };
    let button = Panel {
        glyph: &icons::SQUARE_MENU,
        said: texts.toggle_info_panel,
        help: texts.toggle_info,
        shortcut: Shortcut::Info,
        on: info::is_there(app).then_some(shown),
    };
    let button = button.build(app, look, App::toggle_info);
    if fits { button.key("details") } else { info::menu(app, look, button, layer) }
}

/// The buttons for the terminal and for the panel at the right.
pub fn panels(app: &App, look: &Look) -> [El; 2] {
    let texts = look.texts;
    let (open, place) = (app.open.is_some(), app.terminal_place().is_some());
    let terminal = Panel {
        glyph: &icons::PANEL_BOTTOM,
        said: texts.toggle_terminal,
        help: if place { texts.toggle_terminal } else { texts.no_terminal_here },
        shortcut: Shortcut::Terminal,
        on: place.then(|| app.shows_terminal()),
    };
    let right = Panel {
        glyph: &icons::PANEL_RIGHT,
        said: texts.toggle_right,
        help: if open { texts.toggle_right } else { texts.no_right_here },
        shortcut: Shortcut::RightPanel,
        on: open.then_some(app.panel.open),
    };
    [
        terminal.build(app, look, App::toggle_terminal).key("terminal-panel"),
        right.build(app, look, App::toggle_beside).key("right-panel"),
    ]
}
