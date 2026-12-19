//! One list for every thread and everything the window can do, searched by typing.

use crucible_kit::{Look, Texts};
use crucible_proto::{ThreadId, ThreadState};
use crucible_theme::{font, icons, size};
use rune::{El, Icon, Key, KeyEvent, ScrollSpec, TextEdit, Tx, col, icon, row, text};
use rune_kit::{Dialog, TextInput};

use crate::app::App;
use crate::making::Kind;
use crate::overview;
use crate::picker::title;
use crate::shortcuts::Shortcut;
use crate::sidebar::pick_project;

const WIDTH: f32 = 560.0;
const HEIGHT: f32 = 400.0;
const SEARCH: &str = "palette-search";
/// How many threads are offered before anything is typed.
const RECENT: usize = 6;

/// The open palette.
#[derive(Default)]
pub struct Palette {
    pub search: TextEdit,
    /// The line the arrow keys are on, and what was searched for then. Another search starts at the top.
    line: usize,
    searched: String,
}

impl Palette {
    fn at(&self) -> usize {
        if self.searched == self.search.text { self.line } else { 0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Entry {
    Thread(ThreadId),
    /// One of the project's, by its place.
    Project(usize),
    Action(Action),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Action {
    NewThread,
    AddProject,
    CloneProject,
    CreateProject,
    ToggleSidebar,
    ToggleReview,
    ToggleTerminal,
    ToggleFiles,
    FindContents,
    Settings,
    Stop,
    Pin,
    Settle,
    Archive,
    Move,
    RemoveWorktree,
}

impl App {
    pub fn toggle_palette(&mut self, tx: &mut Tx) {
        if self.palette.take().is_none() {
            self.picker = None;
            self.palette = Some(Palette::default());
            tx.focus_when_shown(SEARCH, false);
        }
    }

    fn palette_key(&mut self, key: &KeyEvent, tx: &mut Tx) -> bool {
        let Some(palette) = &self.palette else { return false };
        let (line, last) = (palette.at(), entries(self, &palette.search.text).len().saturating_sub(1));
        match key.key {
            Key::Escape => self.palette = None,
            Key::Up | Key::Down => {
                let line = if key.key == Key::Up { line.saturating_sub(1) } else { (line + 1).min(last) };
                if let Some(palette) = &mut self.palette {
                    palette.line = line;
                    palette.searched = palette.search.text.clone();
                }
                tx.scroll_into_view(line_key(line));
            }
            Key::Enter => self.follow(line, tx),
            _ => return false,
        }
        true
    }

    fn follow(&mut self, line: usize, tx: &mut Tx) {
        let Some(palette) = self.palette.take() else { return };
        let Some(entry) = entries(self, &palette.search.text).get(line).copied() else {
            self.palette = Some(palette);
            return;
        };
        match (entry, self.open) {
            (Entry::Thread(thread), _) => self.open(thread),
            (Entry::Project(index), _) => self.run_action(index, tx),
            (Entry::Action(Action::NewThread), _) => self.new_thread(None),
            (Entry::Action(Action::AddProject), _) => pick_project(tx),
            (Entry::Action(Action::CloneProject), _) => self.make_project(Kind::Clone, tx),
            (Entry::Action(Action::CreateProject), _) => self.make_project(Kind::Empty, tx),
            (Entry::Action(Action::ToggleSidebar), _) => self.sidebar = !self.sidebar,
            (Entry::Action(Action::ToggleTerminal), _) => self.toggle_terminal(tx),
            (Entry::Action(Action::ToggleReview), _) => self.toggle_changes(),
            (Entry::Action(Action::ToggleFiles), _) => self.toggle_files(),
            (Entry::Action(Action::FindContents), _) => self.find_contents(tx),
            (Entry::Action(Action::Settings), _) => self.toggle_settings(),
            (Entry::Action(Action::Stop), _) => self.stop(),
            (Entry::Action(Action::Pin), Some(thread)) => self.pin(thread),
            (Entry::Action(Action::Settle), Some(thread)) => self.settle(thread, true),
            (Entry::Action(Action::Archive), Some(thread)) => self.archive(thread),
            (Entry::Action(Action::Move), Some(thread)) => self.ask_to_move(thread),
            (Entry::Action(Action::RemoveWorktree), Some(thread)) => self.remove_worktree(thread),
            (Entry::Action(_), None) => {}
        }
    }
}

/// Threads first, then what can be done now.
fn entries(app: &App, search: &str) -> Vec<Entry> {
    let words: Vec<String> = search.split_whitespace().map(str::to_lowercase).collect();
    let mut threads = overview::found(app, search);
    if words.is_empty() {
        // The open one needs no way to it.
        threads.retain(|it| it.state != ThreadState::Archived && Some(it.id) != app.open);
        threads.sort_by_key(|it| std::cmp::Reverse(it.updated));
        threads.truncate(RECENT);
    }
    let actions = actions(app).into_iter().filter(|it| {
        // Found by its name in either language, whichever one the window speaks.
        [Texts::of(Some("de")), Texts::of(None)].into_iter().any(|texts| {
            let name = describe(*it, app, texts).1.to_lowercase();
            words.iter().all(|word| name.contains(word))
        })
    });
    let own = app.actions().iter().enumerate().filter(|(_, it)| {
        let name = it.name.to_lowercase();
        words.iter().all(|word| name.contains(word))
    });
    let own = own.map(|(index, _)| Entry::Project(index));
    threads.iter().map(|it| Entry::Thread(it.id)).chain(own).chain(actions.map(Entry::Action)).collect()
}

fn actions(app: &App) -> Vec<Action> {
    let mut actions = vec![
        Action::NewThread,
        Action::AddProject,
        Action::CloneProject,
        Action::CreateProject,
        Action::ToggleSidebar,
        Action::Settings,
    ];
    if let Some(thread) = app.thread() {
        actions.extend([
            Action::ToggleReview,
            Action::ToggleFiles,
            Action::FindContents,
            Action::ToggleTerminal,
        ]);
        // A working thread can only be stopped, not put away.
        if app.state.active_turn(thread.id).is_some() {
            actions.extend([Action::Stop, Action::Pin]);
        } else {
            actions.push(Action::Pin);
            if thread.state == ThreadState::Active {
                actions.push(Action::Settle);
            }
            actions.push(Action::Archive);
            if app.can_move_thread(thread.id) {
                actions.push(Action::Move);
            }
            if app.can_remove_worktree(thread.id) {
                actions.push(Action::RemoveWorktree);
            }
        }
    }
    actions
}

fn describe(action: Action, app: &App, texts: &Texts) -> (&'static Icon, &'static str) {
    match action {
        Action::NewThread => (&icons::EDIT, texts.new_thread),
        Action::AddProject => (&icons::FOLDER_PLUS, texts.add_project),
        Action::CloneProject => (&icons::GIT_BRANCH, texts.clone_project),
        Action::CreateProject => (&icons::FOLDER_PLUS, texts.create_project),
        Action::ToggleTerminal => (&icons::TERMINAL_2, texts.toggle_terminal),
        Action::ToggleFiles => (&icons::FILE_TEXT, texts.toggle_files),
        Action::FindContents => (&icons::SEARCH, texts.find_contents),
        Action::ToggleReview => (&icons::LAYOUT_SIDEBAR_RIGHT, texts.toggle_changes),
        Action::ToggleSidebar => (&icons::LAYOUT_SIDEBAR, texts.toggle_sidebar),
        Action::Settings => (&icons::SETTINGS, texts.settings),
        Action::Stop => (&icons::PLAYER_STOP_FILLED, texts.stop),
        Action::Pin if app.thread().is_some_and(|it| it.pinned) => (&icons::PIN, texts.unpin),
        Action::Pin => (&icons::PIN, texts.pin),
        Action::Settle => (&icons::CHECK, texts.settle),
        Action::Archive => (&icons::ARCHIVE, texts.archive),
        Action::Move => (&icons::ARROWS_EXCHANGE, texts.move_thread),
        Action::RemoveWorktree => (&icons::FOLDER, texts.worktree_remove),
    }
}

fn shortcut(action: Action) -> Option<Shortcut> {
    Some(match action {
        Action::NewThread => Shortcut::NewThread,
        Action::ToggleSidebar => Shortcut::Sidebar,
        Action::ToggleReview => Shortcut::Changes,
        Action::ToggleTerminal => Shortcut::Terminal,
        Action::ToggleFiles => Shortcut::Files,
        Action::FindContents => Shortcut::FindContents,
        Action::Settings => Shortcut::Settings,
        _ => return None,
    })
}

fn line_key(line: usize) -> String {
    format!("entry-{line}")
}

pub fn palette(app: &App, look: &Look, layer: &mut Vec<El>) {
    let Some(palette) = &app.palette else { return };
    Dialog::new("palette", look.texts.palette)
        .open(true)
        .header(false)
        .body_padded(false)
        .body_scrollable(false)
        .width(WIDTH)
        .height(HEIGHT)
        .on_close(|app: &mut App| app.palette = None)
        .child(body(app, palette, look))
        .build(&look.theme.kit, layer);
}

fn body(app: &App, palette: &Palette, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let field = TextInput::new(&palette.search)
        .plain()
        .label(texts.palette)
        .placeholder(texts.palette)
        .width(None)
        .on_edit(|app: &mut App| match &mut app.palette {
            Some(palette) => &mut palette.search,
            None => &mut app.list.search,
        })
        .on_key_preview(App::palette_key)
        .build(&theme.kit)
        .key(SEARCH);
    let search = row()
        .key("search")
        .w_full()
        .h(size::HEADER)
        .pl(14.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], theme.line)
        .child(icon(&icons::SEARCH, size::ICON).color(theme.muted).a11y_hidden())
        .child(row().key("text").grow(1.0).min_w(0.0).child(field));

    let entries = entries(app, &palette.search.text);
    let mut lines = Vec::new();
    let mut in_actions = None;
    for (line, entry) in entries.iter().enumerate() {
        let action = !matches!(entry, Entry::Thread(_));
        if in_actions != Some(action) {
            in_actions = Some(action);
            let (name, key) = if action { (texts.actions, "actions") } else { (texts.threads, "threads") };
            lines.push(title(name, look).key(key));
        }
        lines.extend(self::line(app, *entry, palette.at() == line, look).map(|it| {
            it.key(line_key(line)).on_press(move |app: &mut App, tx: &mut Tx| app.follow(line, tx))
        }));
    }
    if entries.is_empty() {
        lines.push(title(texts.nothing_found, look).key("nothing"));
    }
    let list = col()
        .key("entries")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .padding(6.0)
        .gap(1.0)
        .scroll(ScrollSpec::default())
        .children(lines);
    col().key("body").w_full().h(HEIGHT).child(search).child(list)
}

fn line(app: &App, entry: Entry, pointed: bool, look: &Look) -> Option<El> {
    let theme = &look.theme;
    let (glyph, name, detail) = match entry {
        Entry::Thread(thread) => {
            let thread = app.state.threads.get(&thread)?;
            let name = if thread.title.is_empty() { look.texts.new_thread } else { &thread.title };
            (&icons::MESSAGE, name, overview::project(app, thread).map(|it| it.name.clone()))
        }
        Entry::Project(index) => {
            let action = app.actions().get(index)?;
            (&icons::TERMINAL_2, action.name.as_str(), Some(action.command.clone()))
        }
        Entry::Action(action) => {
            let (glyph, name) = describe(action, app, look.texts);
            (glyph, name, shortcut(action).and_then(|it| app.shortcuts.label(it)))
        }
    };
    let line = row()
        .w_full()
        .h(size::ROW)
        .px(8.0)
        .gap(10.0)
        .center_y()
        .radius(6.0)
        .hover(theme.raised)
        .cursor(rune::Cursor::Pointer)
        .role("option")
        .label(name)
        .a11y_selected(pointed)
        .child(icon(glyph, size::ICON).color(theme.muted).a11y_hidden())
        .child(text(name.to_owned()).key("name").font(font::UI).color(theme.text).truncate().shrink())
        .children(
            detail.map(|it| text(it).key("detail").font(font::SMALL).color(theme.muted).truncate().shrink()),
        );
    Some(if pointed { line.fill(theme.raised) } else { line })
}
