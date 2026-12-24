//! Where a new thread works: in the folder of the project or in a worktree of its own, and from which branch.

use crucible_kit::{Look, icon_button};
use crucible_proto::{Thread, ThreadId, ThreadState};
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, FocusGroupAxis, Icon, Key, KeyEvent, Tx, col, icon, row, text};
use rune_kit::{Placement, Popover};

use crate::app::App;
use crate::choice::{Of, choice, on_server};
use crate::strip::{beside, fixed, own_branch, quiet};

impl App {
    /// The branch a new thread starts from.
    pub fn start_branch(&self) -> Option<&String> {
        let on = self.repository()?.branch.as_ref();
        if self.apart { self.base().or(on) } else { on }
    }

    /// The thread whose worktree a new one shares, as long as it is there.
    pub fn shared_tree(&self) -> Option<&Thread> {
        self.state.threads.get(&self.beside?).filter(|it| it.gone.is_none())
    }

    /// A thread that has the project's worktree on this branch.
    pub fn tree_on(&self, branch: &str) -> Option<ThreadId> {
        let project = self.in_front()?;
        let there = self.state.threads.values().filter(|it| {
            it.project == Some(project)
                && it.branch.as_deref() == Some(branch)
                && it.gone.is_none()
                && it.state != ThreadState::Archived
        });
        there.max_by_key(|it| it.updated).map(|it| it.id)
    }

    /// Begins another thread where this one works.
    pub fn new_thread_beside(&mut self, thread: ThreadId, tx: &mut Tx) {
        let Some(known) = self.state.threads.get(&thread) else { return };
        let (project, apart) = (known.project, known.branch.is_some());
        self.new_thread(project);
        if apart {
            self.share_tree_of(thread);
        } else {
            (self.apart, self.wished) = (false, true);
        }
        self.write(tx);
    }

    /// The one that was worked in last in a worktree of this project, besides the one that is chosen.
    pub fn previous_tree(&self) -> Option<&Thread> {
        let project = self.project()?;
        let chosen = self.shared_tree().map(|it| &it.workdir);
        let trees = self.state.threads.values().filter(|it| {
            it.project == Some(project)
                && it.branch.is_some()
                && it.gone.is_none()
                && it.state != ThreadState::Archived
                && Some(&it.workdir) != chosen
        });
        trees.max_by_key(|it| it.updated)
    }

    /// A new thread goes on in the worktree that was worked in last.
    pub fn share_tree(&mut self) {
        if let Some(thread) = self.previous_tree().map(|it| it.id) {
            self.share_tree_of(thread);
        }
    }

    fn share_tree_of(&mut self, thread: ThreadId) {
        (self.origin, self.on_branch) = (None, None);
        self.also.clear();
        (self.apart, self.wished, self.beside) = (false, true, Some(thread));
    }

    /// A new thread works on this branch in a worktree, or in the folder of the project with what is checked out there.
    pub fn start_on(&mut self, branch: Option<String>) {
        self.anywhere();
        (self.apart, self.wished, self.on_branch) = (branch.is_some(), true, branch);
    }

    /// The branch another thread can go on with, in the worktree this one has for it.
    pub fn tree_to_share<'a>(&self, thread: &'a Thread) -> Option<&'a str> {
        thread.branch.as_deref().filter(|_| thread.project.is_some() && thread.gone.is_none())
    }

    /// Nothing is chosen any more for where a new thread begins.
    pub fn anywhere(&mut self) {
        (self.origin, self.on_branch, self.work_on) = (None, None, None);
        (self.beside, self.remote) = (None, None);
    }

    /// Whether a new worktree starts at what the server has. `None` if none is made from a branch.
    pub fn starts_at_server(&self) -> Option<bool> {
        let apart = self.starts_apart() && self.on_branch.is_none();
        apart.then(|| self.remote.unwrap_or(self.state.trees.of(self.project()).0))
    }

    /// Whether a new thread is written that can begin in more than one place.
    pub fn starts_somewhere(&self) -> bool {
        let written = self.open.is_none() && self.page.is_none() && self.board.is_none();
        written && self.palette.is_none() && has_choice(self)
    }

    pub fn toggle_folders(&mut self, tx: &mut Tx) {
        self.folders = !self.folders;
        tx.focus_when_shown(folder_key(self.apart), tx.focus_visible());
    }
}

pub fn sign(apart: bool) -> &'static Icon {
    if apart { &icons::FOLDER_GIT_2 } else { &icons::FOLDER }
}

/// What is said about the folder.
pub fn folder_words(app: &App, look: &Look) -> String {
    let texts = look.texts;
    let said = match app.thread() {
        Some(thread) if thread.branch.is_some() => {
            let last = thread.workdir.rsplit(['/', '\\']).find(|it| !it.is_empty());
            return last.unwrap_or(&thread.workdir).to_owned();
        }
        Some(_) => texts.local_checkout,
        None if app.apart => texts.new_worktree,
        None if app.shared_tree().is_some() => texts.current_worktree,
        None => texts.current_checkout,
    };
    said.to_owned()
}

/// The sign of what is chosen.
pub fn now(app: &App) -> &'static Icon {
    if app.shared_tree().is_some() { &icons::FOLDER_GIT } else { sign(app.apart) }
}

/// What the button for the branch says.
pub fn branch_words(app: &App, look: &Look) -> String {
    if let Some(thread) = app.thread() {
        let on = || app.repository_in_front()?.branch.clone();
        return thread.branch.clone().or_else(on).unwrap_or_else(|| look.texts.select_ref.to_owned());
    }
    if let Some(branch) = app.on_branch.as_ref().filter(|_| app.apart) {
        return branch.clone();
    }
    if let Some(branch) = app.shared_tree().and_then(|it| it.branch.as_ref()) {
        return branch.clone();
    }
    match app.start_branch() {
        // A branch of the server says so itself.
        Some(branch) if app.starts_at_server() == Some(true) && !on_server(app, branch) => {
            look.texts.from_ref_remote.replace("{}", branch)
        }
        Some(branch) if app.apart => look.texts.from_ref.replace("{}", branch),
        Some(branch) => branch.clone(),
        None => look.texts.select_ref.to_owned(),
    }
}

/// Whether there is a choice: only a repository has worktrees and branches.
pub fn has_choice(app: &App) -> bool {
    if let Some(thread) = app.thread() {
        return thread.branch.is_some() || app.repository_in_front().is_some();
    }
    app.origin.is_none() && app.repository().is_some()
}

/// Its sign says enough here, and more of it on hover.
pub fn folder(app: &App, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    let texts = look.texts;
    if let Some(thread) = app.thread().filter(|_| has_choice(app)) {
        let glyph = if thread.branch.is_some() { &icons::FOLDER_GIT } else { &icons::FOLDER };
        let said = folder_words(app, look);
        return Some(
            fixed(glyph, &said, true, look).key("workspace").help(format!("{said}\n{}", thread.workdir)),
        );
    }
    if app.open.is_none() && app.origin.is_some() {
        return Some(earlier(look));
    }
    if !has_choice(app) {
        return None;
    }
    let said = folder_words(app, look);
    let trigger = quiet(now(app), &said, true, look)
        .label(texts.workspace)
        .description(said.clone())
        .help(said)
        .expanded(app.folders)
        .on_press(App::toggle_folders);
    let mut popover = Popover::new("workspace-menu")
        .trigger(trigger)
        .label(texts.workspace)
        .open(app.folders)
        .placement(Placement::BottomStart)
        .boundary(crate::view::BELOW_BAR)
        .padding(4.0)
        .on_key(|app: &mut App, key: &KeyEvent, _: &mut Tx| {
            key.key == Key::Escape && std::mem::take(&mut app.folders)
        })
        .on_close(|app: &mut App| app.folders = false);
    if app.folders && app.previous_tree().is_some() {
        popover = popover.width(PREVIOUS);
    }
    if app.folders {
        popover = popover.child(folders(app, look));
    }
    Some(popover.build(&look.theme.kit, layer))
}

pub fn folder_key(apart: bool) -> &'static str {
    if apart { "new-worktree" } else { "current-checkout" }
}

pub fn folders(app: &App, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let line = |apart: bool, words: &'static str| {
        let on = app.apart == apart;
        row()
            .key(folder_key(apart))
            .w_full()
            .h(29.0)
            .px(8.0)
            .gap(6.0)
            .center_y()
            .radius(4.0)
            .fill(if on { t.foreground.alpha(0.08) } else { Color::TRANSPARENT })
            .hover(t.foreground.alpha(0.08))
            .cursor(Cursor::Pointer)
            .role("menuitemradio")
            .checked(on)
            .label(words)
            .focusable(true)
            .focus_ring(2.0, -2.0, t.ring)
            .child(
                icon(if on { now(app) } else { sign(apart) }, 12.0).color(t.muted_foreground).a11y_hidden(),
            )
            .child(text(words).font(font::UI).color(t.foreground))
            .on_press(move |app: &mut App, tx: &mut Tx| {
                // What is chosen already stays as it is.
                if app.apart != apart {
                    app.beside = None;
                }
                (app.apart, app.folders, app.details.folders) = (apart, false, false);
                app.wished = true;
                app.write(tx);
            })
    };
    let title = text(texts.workspace).font(font::SMALL_MEDIUM).color(t.muted_foreground);
    col().w_full().child(row().key("title").h(28.0).px(8.0).center_y().child(title)).child(
        col()
            .key("all")
            .w_full()
            .role("menu")
            .label(texts.workspace)
            .focus_group()
            .focus_group_axis(FocusGroupAxis::Both)
            .child(line(
                false,
                if app.shared_tree().is_some() { texts.current_worktree } else { texts.current_checkout },
            ))
            .child(line(true, texts.new_worktree))
            .children(app.previous_tree().map(|it| previous(it, look))),
    )
}

/// How wide the menu is with the name of that branch.
const PREVIOUS: f32 = 336.0;

/// The worktree that was worked in last, with its branch.
fn previous(thread: &Thread, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let branch = thread.branch.clone().unwrap_or_default();
    let words = col()
        .key("words")
        .min_w(0.0)
        .shrink()
        .child(text(texts.previous_worktree).font(font::UI).color(t.foreground))
        .child(text(branch.clone()).key("branch").font(font::SMALL).color(t.muted_foreground).truncate());
    row()
        .key("previous-worktree")
        .w_full()
        .px(8.0)
        .py(4.0)
        .gap(6.0)
        .items_start()
        .radius(4.0)
        .hover(t.foreground.alpha(0.08))
        .cursor(Cursor::Pointer)
        .role("menuitemradio")
        .checked(false)
        .label(format!("{}, {branch}", texts.previous_worktree))
        .focusable(true)
        .focus_ring(2.0, -2.0, t.ring)
        .child(icon(&icons::HISTORY, 12.0).mt(4.0).color(t.muted_foreground).a11y_hidden())
        .child(words)
        .on_press(|app: &mut App, tx: &mut Tx| {
            (app.folders, app.details.folders) = (false, false);
            app.share_tree();
            app.write(tx);
        })
}

/// The files of an earlier message, which are always in a worktree of their own.
fn earlier(look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let not = icon_button(look, &icons::X, texts.current_files)
        .key("no-origin")
        .size(size::TARGET, size::TARGET)
        .on_press(|app: &mut App| app.origin = None);
    row()
        .key("origin")
        .min_w(0.0)
        .shrink()
        .pl(8.0)
        .gap(6.0)
        .center_y()
        .child(icon(&icons::HISTORY, 12.0).color(t.muted_foreground).a11y_hidden())
        .child(text(texts.earlier_files).font(font::SMALL).color(t.muted_foreground).truncate().shrink())
        .child(not)
}

pub fn branch(app: &App, look: &Look, short: bool, layer: &mut Vec<El>) -> Option<El> {
    if !has_choice(app) {
        return None;
    }
    let said = branch_words(app, look);
    if app.thread().is_some_and(|it| it.branch.is_some()) && app.repository_in_front().is_none() {
        return Some(own_branch(&said, short, look));
    }
    if app.shared_tree().is_some() {
        // Another one there would be another one for its threads too.
        return Some(beside(&said, short, look, fixed).key("shared-branch").help(said));
    }
    let trigger = beside(&said, short, look, quiet)
        .label(look.texts.branch_is.replace("{}", &said))
        .help(said)
        .role("combobox");
    Some(choice(app, Of::Branches, trigger, look, layer))
}
