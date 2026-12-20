//! What a turn changed, as a card at its end.

use std::collections::HashMap;

use crucible_kit::{change_bars, counts, file_name, said_counts};
use crucible_proto::{Conversation, ItemId, ItemKind, ToolState, TurnId};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, IntoPressHandler, Tx, col, icon, row, spacer, text};
use rune_kit::diff::{DiffState, FileStatus};

use crate::view::{Rows, inside};

/// So many files are shown at first.
const FILES: usize = 3;

/// A file that a turn changed, with all edits together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Changed {
    pub path: String,
    pub added: usize,
    pub removed: usize,
    pub status: FileStatus,
}

/// What the edits of each turn add up to, the largest change first.
pub(crate) fn changed(
    conversation: &Conversation,
    diffs: &HashMap<ItemId, DiffState>,
) -> HashMap<TurnId, Vec<Changed>> {
    let mut turns: HashMap<TurnId, Vec<Changed>> = HashMap::new();
    for item in &conversation.items {
        let ItemKind::Tool(tool) = &item.kind else { continue };
        let Some(diff) = diffs.get(&item.id).filter(|_| tool.state == ToolState::Done) else { continue };
        let files = turns.entry(item.turn).or_default();
        for (at, file) in diff.files().iter().enumerate() {
            // The tool names it as the rest of the conversation does.
            let path = if at == 0 && !tool.title.is_empty() { &tool.title } else { file.path() };
            let (added, removed) = (file.additions(), file.deletions());
            match files.iter_mut().find(|it| it.path == path) {
                Some(known) => {
                    known.added += added;
                    known.removed += removed;
                    if file.status == FileStatus::Deleted {
                        known.status = file.status;
                    }
                }
                None => files.push(Changed { path: path.to_owned(), added, removed, status: file.status }),
            }
        }
    }
    turns.retain(|_, files| !files.is_empty());
    for files in turns.values_mut() {
        files.sort_by_key(|it| std::cmp::Reverse(it.added + it.removed));
    }
    turns
}

impl<S: 'static> Rows<'_, S> {
    pub(crate) fn changed(&self, state: &S, turn: TurnId) -> El {
        let (theme, texts, access) = (&self.look.theme, self.look.texts, self.access);
        let Some(files) = self.chat.changed.get(&turn) else { return col() };
        let (added, removed) = files.iter().fold((0, 0), |sum, it| (sum.0 + it.added, sum.1 + it.removed));
        let newest = self.chat.last_turn().is_some_and(|it| it.id == turn);
        // Going back to before an older turn would undo the later ones too.
        let undo = (newest && (access.can_go_back)(state))
            .then(|| self.word(texts.undo, move |state: &mut S| (access.go_back)(state, turn)).key("undo"));
        let header = row()
            .key("header")
            .w_full()
            .h(size::BLOCK_HEADER)
            .px(12.0)
            .gap(8.0)
            .center_y()
            .child(
                text((texts.files_changed)(files.len()))
                    .key("files")
                    .font(font::UI_MEDIUM)
                    .color(theme.text)
                    .truncate()
                    .shrink(),
            )
            .children(counts(self.look, added, removed))
            .child(
                self.word(texts.view_changes, move |state: &mut S, tx: &mut Tx| {
                    (access.show_changes)(state, turn, None, tx);
                })
                .key("view"),
            )
            .child(spacer())
            .children(undo);
        let key = format!("changed-{turn}");
        let all = self.chat.is_open(&key, false);
        let shown = if all { files.len() } else { FILES };
        let mut lines: Vec<El> =
            files.iter().take(shown).enumerate().map(|(at, it)| self.file(turn, at, it)).collect();
        if files.len() > FILES {
            let said =
                if all { texts.show_less.to_owned() } else { (texts.more_threads)(files.len() - FILES) };
            let write = access.write;
            lines.push(
                line()
                    .key("more")
                    .pl(32.0)
                    .hover_fill(theme.raised)
                    .cursor(Cursor::Pointer)
                    .role("button")
                    .label(said.clone())
                    .focusable(true)
                    .child(text(said).font(font::UI).color(theme.muted))
                    .on_press(move |state: &mut S| write(state).toggle(&key, false)),
            );
        }
        col()
            .w_full()
            .my(6.0)
            .radius(size::CARD_RADIUS)
            .clip_rounded(size::CARD_RADIUS)
            .fill(theme.panel)
            .border(1.0, theme.line)
            .child(header)
            .child(col().key("rule").w_full().h(1.0).fill(theme.line))
            .child(col().key("lines").w_full().padding(4.0).children(lines))
    }

    /// A word to press that takes no more room than it needs.
    fn word<M>(&self, said: &str, press: impl IntoPressHandler<M>) -> El {
        row()
            .h(size::TARGET)
            .px(6.0)
            .center_y()
            .radius(4.0)
            .hover_fill(self.look.theme.raised)
            .cursor(Cursor::Pointer)
            .role("button")
            .label(said.to_owned())
            .focusable(true)
            .child(text(said.to_owned()).font(font::UI).color(self.look.theme.muted))
            .on_press(press)
    }

    fn file(&self, turn: TurnId, at: usize, file: &Changed) -> El {
        let (theme, show) = (&self.look.theme, self.access.show_changes);
        let prose = ["md", "txt", "rst"].iter().any(|it| file.path.ends_with(&format!(".{it}")));
        let glyph = if prose { &icons::FILE_TEXT } else { &icons::CODE };
        let letter = match file.status {
            FileStatus::Added => Some(("A", theme.added)),
            FileStatus::Deleted => Some(("D", theme.removed)),
            _ => None,
        };
        let [name, folder] = file_name(self.look, &file.path);
        let shown = line()
            .key(format!("file-{at}"))
            .hover_group()
            .child(icon(glyph, size::ICON).color(theme.muted).key("sign").a11y_hidden())
            .child(name.font(font::UI).truncate())
            .children(letter.map(|(it, ink)| text(it).key("status").font(font::SMALL_MEDIUM).color(ink)))
            .child(folder.group_opacity(0.0, 1.0))
            .child(spacer())
            .child(change_bars(self.look, file.added, file.removed));
        let said = format!("{} {}", file.path, said_counts(file.added, file.removed));
        let Some(path) = inside(&file.path).map(str::to_owned) else {
            return shown.role("listitem").label(said);
        };
        shown
            .hover_fill(theme.raised)
            .cursor(Cursor::Pointer)
            .role("button")
            .label(said)
            .focusable(true)
            .on_press(move |state: &mut S, tx: &mut Tx| show(state, turn, Some(&path), tx))
    }
}

fn line() -> El {
    row().w_full().h(size::ROW).px(8.0).gap(8.0).center_y().radius(size::CONTROL_RADIUS)
}
