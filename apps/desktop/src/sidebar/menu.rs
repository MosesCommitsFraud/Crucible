//! What can be done with a thread and with a project.

use crucible_kit::Look;
use crucible_proto::ThreadId;
use crucible_theme::{font, icons, size};
use rune::{El, Icon, TextEdit, Tx, el, icon, row, spacer, text};
use rune_kit::{MenuEntry, MenuItem};

use super::button;
use crate::app::App;
use crate::overview::{self, Grouping, Only, Shelf, shelf};

mod marked;
mod project;
mod thread;
mod unsent;

pub use project::project_menu;
pub use thread::thread_menu;
pub use unsent::unsent_menu;

/// The picture stands closer to the edge than the kit puts it.
pub const LEAD: f32 = -4.0;

/// The part of a menu that is open beside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Submenu {
    Snooze,
    Settling,
    Copy,
    /// Where it can go on.
    Goals,
    /// The area of a project.
    Area,
}

/// The field a thread is renamed in.
pub const RENAME: &str = "rename-field";

/// The agent the list is limited to, and the way back to all of them.
pub fn limits(app: &App, look: &Look) -> Option<El> {
    let (only, texts) = (&app.list.only, look.texts);
    let account = app.accounts.iter().find(|it| Some(&it.id) == only.account.as_ref())?;
    let said = format!("{} {}", texts.only, account.name);
    let all = |app: &mut App| app.limit(Only { account: None, ..app.list.only.clone() });
    Some(
        row()
            .key("limits")
            .w_full()
            .h(size::ROW)
            .pl(18.0)
            .pr(12.0)
            .center_y()
            .child(text(said).font(font::SMALL).color(look.theme.t.sidebar_foreground).truncate().shrink())
            .child(spacer())
            .child(button(&icons::X, texts.show_all, look, 24.0, 14.0).key("show-all").on_press(all)),
    )
}

impl App {
    /// The name of a thread becomes a field, wherever it stands in the list.
    pub fn rename_in_sidebar(&mut self, id: ThreadId, tx: &mut Tx) {
        let Some(thread) = self.state.threads.get(&id) else { return };
        let title = TextEdit::new(&thread.title);
        self.sidebar = true;
        self.unfold(id);
        self.list.renaming = Some((id, title));
        tx.focus_when_shown(RENAME, tx.focus_visible());
    }

    /// Opens up what hides the row of a thread: its project in the list, or the shelf it lies on.
    pub fn unfold(&mut self, id: ThreadId) {
        let Some(thread) = self.state.threads.get(&id) else { return };
        match shelf(self, thread) {
            Shelf::Active if overview::grouping(self) == Grouping::State => {
                let section = overview::section(self, thread);
                self.list.folded.remove(&section);
            }
            Shelf::Active => {
                if let Some(project) = thread.project {
                    self.fold_project(project, false);
                }
            }
            Shelf::Snoozed => self.list.snoozed = true,
            Shelf::Settled => self.list.settled = true,
            Shelf::Archived => {}
        }
    }

    /// Shows what was put off, from somewhere else than its heading.
    pub fn show_snoozed(&mut self, tx: &mut Tx) {
        (self.page, self.sidebar) = (None, true);
        self.list.search = TextEdit::default();
        self.list.snoozed = true;
        tx.scroll_into_view_in("column", "snoozed");
    }

    /// Opens a thread from somewhere else than its row. The list shows the row then, also where the user had
    /// folded it away, so that one sees where one is.
    pub fn go_to(&mut self, id: ThreadId) {
        self.unfold(id);
        self.open(id);
    }
}

/// A line of a menu, with its picture as the reference draws it.
pub fn item(look: &Look, glyph: &'static Icon, name: impl Into<String>, key: &str) -> MenuItem {
    let sign = icon(glyph, size::ICON).color(look.theme.t.muted_foreground).ml(LEAD).a11y_hidden();
    MenuItem::new(name).key(key).lead(sign)
}

/// The same for what cannot be taken back.
fn harmful(look: &Look, glyph: &'static Icon, name: impl Into<String>, key: &'static str) -> MenuItem {
    let sign = icon(glyph, size::ICON).color(look.theme.t.destructive_foreground).ml(LEAD).a11y_hidden();
    MenuItem::new(name).key(key).lead(sign).danger(true)
}

/// A line between the parts of a menu, which stays off its edges.
fn apart(look: &Look) -> El {
    el().h(1.0).mx(8.0).my(4.0).fill(look.theme.t.border).role("separator")
}

/// More lines beside one, while the pointer is there or it was opened with a key.
fn more(app: &App, item: MenuItem, which: Submenu, lines: Vec<MenuEntry>) -> MenuItem {
    item.submenu(lines, app.list.submenu == Some(which)).on_submenu(move |app: &mut App, open| {
        if open {
            app.list.submenu = Some(which);
        } else {
            app.list.submenu.take_if(|it| *it == which);
        }
    })
}

/// The times that threads can be put off until.
fn snooze(app: &App, look: &Look, name: impl Into<String>, threads: Vec<ThreadId>) -> MenuItem {
    let texts = look.texts;
    let mut lines: Vec<_> = crate::snooze::presets(app.now, &app.state.defaults.later, texts)
        .into_iter()
        .map(|it| {
            let threads = threads.clone();
            let line = MenuItem::new(it.name).key(it.key);
            let line = it.when.into_iter().fold(line, MenuItem::shortcut);
            MenuEntry::item(line.on_select(move |app: &mut App| {
                app.close_menu();
                app.list.marks.clear();
                app.snooze(threads.clone(), it.until);
            }))
        })
        .collect();
    let own = MenuItem::new(texts.custom).key("custom").on_select_tx(move |app: &mut App, tx| {
        app.close_menu();
        app.choose_snooze(threads.clone(), tx);
    });
    lines.extend([MenuEntry::Custom(apart(look)), MenuEntry::item(own)]);
    more(app, item(look, &icons::CLOCK, name, "snooze"), Submenu::Snooze, lines)
}

impl App {
    pub fn close_menu(&mut self) {
        self.list.menu = None;
        self.list.project_menu = None;
        self.list.unsent_menu = None;
        self.list.submenu = None;
        self.head.menu = false;
    }
}
