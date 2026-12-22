//! The dialog for a commit: where it goes, which files it takes, and what it says.

use std::collections::HashSet;

use crucible_kit::{Button, Kind, Look, Size, ground, working};
use crucible_proto::{Failure, ThreadId, Touched};
use crucible_theme::{font, size};
use rune::{Color, Cursor, El, ScrollSpec, Shadow, TextEdit, TextStyle, Tx, col, row, spacer, text};
use rune_kit::{Checkbox, TextArea};

use super::{Committing, Leaving, Onward, notes};
use crate::app::App;
use crate::others::below;
use crate::sheet::Sheet;

const FIELD: &str = "commit-message";
const WIDTH: f32 = 512.0;
/// How high the list of the files is.
const LIST: f32 = 176.0;
const PATH: TextStyle = TextStyle::new(14.0, 400.0).mono().lh(20.0);
/// How wide a letter of a path is.
const LETTER: f32 = 14.0 * 0.6;
/// What is left for a path and its counts in the list, and what a box to check takes of that.
const ROOM: f32 = WIDTH - 2.0 * 25.0 - 2.0 * 12.0 - 2.0 * 4.0 - 2.0 * 8.0;
const BOX: f32 = 26.0;

impl App {
    /// Opens the dialog, with what was refused before if there is something.
    pub fn start_commit(&mut self, tx: &mut Tx) {
        let Some(leaving) = &mut self.leaving else { return };
        let kept = leaving.kept.take().unwrap_or_default();
        leaving.commit = Some(Committing { files: None, choosing: false, ..kept });
        if let (Some(thread), Some(link)) = (self.spot(), &self.link) {
            link.uncommitted(thread);
        }
        tx.focus_when_shown(FIELD, false);
    }

    pub fn uncommitted_known(&mut self, thread: ThreadId, found: Result<Vec<Touched>, Failure>) {
        if self.open != Some(thread) {
            return;
        }
        let Some(committing) = self.leaving.as_mut().and_then(|it| it.commit.as_mut()) else { return };
        match found {
            Ok(files) => committing.files = Some(files),
            Err(problem) => self.problem = Some(problem),
        }
    }

    fn cancel_commit(&mut self) {
        if let Some(leaving) = &mut self.leaving {
            leaving.commit = None;
        }
    }

    fn send_commit(&mut self, apart: bool) {
        let Some(part) = self.committing().map(|it| it.part(apart)) else { return };
        if self.commit(part, Onward::Stay)
            && let Some(leaving) = &mut self.leaving
        {
            leaving.sent = leaving.commit.take();
        }
    }

    fn committing(&mut self) -> Option<&mut Committing> {
        self.leaving.as_mut()?.commit.as_mut()
    }

    fn message(&mut self) -> &mut TextEdit {
        let leaving = self.leaving.get_or_insert_default();
        leaving.commit.as_mut().map_or(&mut leaving.nothing, |it| &mut it.message)
    }

    fn choose_files(&mut self) {
        if let Some(committing) = self.committing() {
            committing.choosing = !committing.choosing;
        }
    }

    fn take_all(&mut self) {
        let Some(committing) = self.committing() else { return };
        committing.without = if committing.has_all() {
            committing.files.iter().flatten().map(|it| it.path.clone()).collect()
        } else {
            HashSet::new()
        };
    }

    fn take_file(&mut self, path: &str) {
        if let Some(committing) = self.committing()
            && !committing.without.remove(path)
        {
            committing.without.insert(path.to_owned());
        }
    }
}

pub fn dialog(app: &App, leaving: &Leaving, committing: &Committing, look: &Look, layer: &mut Vec<El>) {
    let texts = look.texts;
    let some = committing.files.is_none() || committing.chosen().next().is_some();
    let ready = app.can_commit() && some;
    let goes = |path: &str| !committing.without.contains(path);
    let notes = notes::guarded(&leaving.found, look)
        .filter(|_| leaving.is_usual())
        .into_iter()
        .chain(notes::large(&leaving.found, goes, look));
    let body = col()
        .gap(16.0)
        .child(about(app, leaving, committing, look))
        .children(notes)
        .child(message(committing, look));
    let button = |words, kind| Button::new(words).kind(kind).size(Size::Sm);
    let apart = button(texts.commit_apart, Kind::Outline).enabled(ready);
    let commit = button(texts.commit, Kind::Main).enabled(ready);
    let buttons = vec![
        button(texts.cancel, Kind::Outline).build(look, App::cancel_commit).key("cancel"),
        apart.build(look, |app: &mut App| app.send_commit(true)).key("apart"),
        commit.build(look, |app: &mut App| app.send_commit(false)).key("act"),
    ];
    let (title, why) = (texts.commit_changes, texts.commit_changes_detail);
    let back = App::cancel_commit;
    Sheet { key: "commit", title, why, width: WIDTH, body: Some(body), buttons, back }.bare(look, layer);
}

fn thin(look: &Look) -> Color {
    if look.theme.dark { Color::WHITE.alpha(0.05) } else { Color::BLACK.alpha(0.05) }
}

/// Where the commit goes, and which files it takes.
fn about(app: &App, leaving: &Leaving, committing: &Committing, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let t = &theme.t;
    let name = |said: &str| text(said.to_owned()).font(font::UI).color(t.muted_foreground);
    let value = |said: &str| text(said.to_owned()).font(font::UI_MEDIUM).color(t.foreground);
    let other = app.front().map(|it| it.rsplit(['/', '\\']).next().unwrap_or(it));
    let project = app.project().and_then(|it| app.state.projects.get(&it)).map(|it| it.name.as_str());
    let folder = other.or(project).unwrap_or_default();
    let branch = leaving.found.branch.as_deref().unwrap_or(texts.detached);
    let usual = leaving
        .is_usual()
        .then(|| text(texts.usual_branch).key("usual").font(font::UI).color(t.warning_foreground));
    let names = col().gap(4.0).child(name(texts.git_folder)).child(name(texts.name_branch));
    let values = col()
        .gap(4.0)
        .grow(1.0)
        .min_w(0.0)
        .child(value(folder).truncate())
        .child(row().gap(8.0).justify_between().child(value(branch).truncate().shrink()).children(usual));
    let (total, chosen) = (committing.files.as_ref().map_or(0, Vec::len), committing.chosen().count());
    let every = (committing.choosing && total > 0).then(|| {
        Checkbox::new(committing.has_all())
            .indeterminate(!committing.has_all() && chosen > 0)
            .label(texts.include_all)
            .hide_label()
            .on_toggle(App::take_all)
            .build(&theme.kit)
            .key("every")
            .padding(4.0)
            .mx(-4.0)
            .my(-4.0)
    });
    let some = (!committing.has_all() && !committing.choosing).then(|| {
        let said = texts.some_of.replacen("{}", &chosen.to_string(), 1);
        name(&said.replacen("{}", &total.to_string(), 1)).key("some")
    });
    let edit = (total > 0).then(|| {
        let said = if committing.choosing { texts.done_choosing } else { texts.edit };
        Button::new(said).kind(Kind::Ghost).size(Size::Xs).build(look, App::choose_files).key("edit")
    });
    let head = row()
        .key("files")
        .w_full()
        .min_h(size::TARGET)
        .gap(8.0)
        .center_y()
        .children(every)
        .child(name(texts.pull_files))
        .children(some)
        .child(spacer())
        .children(edit);
    let below = match &committing.files {
        None => row().h(20.0).center_y().child(working(look, t.muted_foreground)),
        Some(files) if files.is_empty() => value(texts.none_touched),
        Some(files) => list(app, files, committing, look),
    };
    col()
        .key("about")
        .w_full()
        .padding(12.0)
        .gap(12.0)
        .radius(size::CARD_RADIUS)
        .fill(if theme.dark { Color::WHITE.alpha(0.035) } else { t.background })
        .border(1.0, thin(look))
        .child(row().key("where").w_full().gap(8.0).child(names).child(values))
        .child(col().w_full().gap(4.0).child(head).child(below.key("taken")))
}

fn list(app: &App, files: &[Touched], committing: &Committing, look: &Look) -> El {
    let theme = &look.theme;
    let rows = files.iter().map(|it| file(app, it, committing, look));
    let list = col()
        .key("list")
        .w_full()
        .h(LIST)
        .padding(4.0)
        .gap(4.0)
        .radius(size::CONTROL_RADIUS)
        .fill(if theme.dark { Color::WHITE.alpha(0.025) } else { theme.t.card })
        .border(1.0, thin(look))
        .scroll(ScrollSpec::default())
        .children(rows);
    let sum = |of: fn((u32, u32)) -> u32| committing.chosen().filter_map(|it| it.lines).map(of).sum();
    let total = counts((sum(|it| it.0), sum(|it| it.1)), look).key("total");
    col().w_full().gap(8.0).child(list).child(row().w_full().justify_end().child(total))
}

fn counts((added, removed): (u32, u32), look: &Look) -> El {
    let theme = &look.theme;
    let part = |said: String, color| text(said).font(PATH).color(color);
    row()
        .child(part(format!("+{added}"), theme.added))
        .child(part(" / ".into(), theme.t.muted_foreground))
        .child(part(format!("-{removed}"), theme.removed))
}

/// Its end, if not all of it fits. That says more than its beginning.
fn end_of(path: &str, room: f32) -> String {
    let fits = (room / LETTER).max(8.0) as usize;
    match path.chars().count() {
        all if all <= fits => path.to_owned(),
        all => std::iter::once('…').chain(path.chars().skip(all - fits + 1)).collect(),
    }
}

fn file(app: &App, file: &Touched, committing: &Committing, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let t = &theme.t;
    let stays = committing.without.contains(&file.path);
    let take = committing.choosing.then(|| {
        let path = file.path.clone();
        Checkbox::new(!stays)
            .label(texts.include_file.replacen("{}", &file.path, 1))
            .hide_label()
            .on_toggle(move |app: &mut App| app.take_file(&path))
            .build(&theme.kit)
            .key("take")
            .padding(4.0)
            .mx(-4.0)
            .my(-4.0)
    });
    let lines = file.lines.unwrap_or_default();
    let (said, wide) = if stays {
        (text(texts.excluded).font(PATH).color(t.muted_foreground), texts.excluded.chars().count())
    } else {
        (counts(lines, look), format!("+{} / -{}", lines.0, lines.1).len())
    };
    let room = ROOM - if committing.choosing { BOX } else { 0.0 } - 12.0 - wide as f32 * LETTER;
    let ink = if stays { t.muted_foreground } else { t.foreground };
    let path = text(end_of(&file.path, room)).key("path").font(PATH).color(ink);
    let open = row()
        .key("open")
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .gap(12.0)
        .center_y()
        .justify_between()
        .child(path.truncate().shrink())
        .child(said);
    let open = if app.own_folder().is_some() {
        // Another repository lies somewhere else than the thread works.
        let path = app.front().map_or_else(|| file.path.clone(), |it| below(it, &file.path));
        open.cursor(Cursor::Pointer)
            .role("button")
            .label(texts.open_named_in_editor.replacen("{}", &file.path, 1))
            .help(file.path.clone())
            .focusable(true)
            .on_press(move |app: &mut App, tx: &mut Tx| app.open_in_usual(&path, tx))
    } else {
        open
    };
    row()
        .key(format!("file-{}", file.path))
        .w_full()
        .h(28.0)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(size::SMALL_ROW_RADIUS)
        .hover_fill(t.accent.alpha(t.accent.a * 0.5))
        .children(take)
        .child(open)
}

fn message(committing: &Committing, look: &Look) -> El {
    let texts = look.texts;
    let label = text(texts.commit_message_optional).font(font::UI_MEDIUM).color(look.theme.t.foreground);
    let input = TextArea::new(&committing.message)
        .plain()
        .label(texts.commit_message_optional)
        .placeholder(texts.written_if_empty)
        .auto_grow(3, 12)
        .width(None)
        .on_edit(App::message)
        .build(&look.theme.kit)
        .key(FIELD);
    col().key("message").w_full().gap(4.0).child(label).child(framed(input, 66.0, look))
}

/// Around a field of several lines.
pub fn framed(input: El, high: f32, look: &Look) -> El {
    row()
        .w_full()
        .min_h(high)
        .px(2.0)
        .items_start()
        .radius(size::CONTROL_RADIUS)
        .fill(ground(look))
        .border(1.0, look.theme.t.input)
        .box_shadow(Shadow { y: 1.0, blur: 2.0, color: Color::BLACK.alpha(0.05), ..Shadow::default() })
        // It brings more room above and below its words than there is here.
        .child(input.grow(1.0).my(-3.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_path_shows_its_end() {
        assert_eq!(end_of("src/main.rs", 200.0), "src/main.rs");
        assert_eq!(end_of("one/two/three/four.rs", 10.0 * LETTER + 1.0), "…e/four.rs");
    }
}
