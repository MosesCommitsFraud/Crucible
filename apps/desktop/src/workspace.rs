//! Where a new thread works: in the folder of the project or in a worktree of its own, and from which branch.

use crucible_kit::{Look, icon_button};
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, FocusGroupAxis, Icon, Key, KeyEvent, Tx, col, icon, row, text};
use rune_kit::{Placement, Popover};

use crate::app::App;
use crate::choice::{Of, choice};
use crate::strip::{fixed, own_branch, quiet};

impl App {
    /// The branch a new thread starts from.
    pub fn start_branch(&self) -> Option<&String> {
        let on = self.repository()?.branch.as_ref();
        if self.apart { self.base().or(on) } else { on }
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
        None => texts.current_checkout,
    };
    said.to_owned()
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
    match app.start_branch() {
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

pub fn folder(app: &App, look: &Look, short: bool, layer: &mut Vec<El>) -> Option<El> {
    let texts = look.texts;
    if let Some(thread) = app.thread().filter(|_| has_choice(app)) {
        let glyph = if thread.branch.is_some() { &icons::FOLDER_GIT } else { &icons::FOLDER };
        let said = folder_words(app, look);
        return Some(fixed(glyph, &said, short, look).key("workspace").help(thread.workdir.clone()));
    }
    if app.open.is_none() && app.origin.is_some() {
        return Some(earlier(look));
    }
    if !has_choice(app) {
        return None;
    }
    let said = folder_words(app, look);
    let trigger = quiet(sign(app.apart), &said, short, look)
        .label(texts.workspace)
        .description(said.clone())
        .help(said)
        .expanded(app.folders)
        .on_press(|app: &mut App, tx: &mut Tx| {
            app.folders = !app.folders;
            tx.focus_when_shown(folder_key(app.apart), true);
        });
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
            .child(icon(sign(apart), 12.0).color(t.muted_foreground).a11y_hidden())
            .child(text(words).font(font::UI).color(t.foreground))
            .on_press(move |app: &mut App, tx: &mut Tx| {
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
            .child(line(false, texts.current_checkout))
            .child(line(true, texts.new_worktree)),
    )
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
    if app.thread().is_some_and(|it| it.branch.is_some()) {
        return Some(own_branch(&said, short, look));
    }
    let trigger = quiet(&icons::GIT_BRANCH, &said, short, look)
        .label(look.texts.branch_is.replace("{}", &said))
        .help(said)
        .role("combobox");
    Some(choice(app, Of::Branches, trigger, look, layer))
}
