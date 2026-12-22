use crucible_kit::{Look, Texts, placeholder};
use crucible_proto::Section;
use crucible_theme::{font, size};
use rune::{El, Tx, col, row, spacer, text};
use rune_kit::diff::{DiffLabel, DiffRowKind, DiffView, FileStatus};

use crate::rows::{Paper, gaps, lines};
use crate::{Found, Review, Source, bar, comments, find, head};

/// How the view finds its state within the window's, and what it cannot do by itself.
pub struct Access<S> {
    pub read: fn(&S) -> &Review,
    pub write: fn(&mut S) -> &mut Review,
    pub choose: fn(&mut S, Source),
    /// The changes should be read again.
    pub refresh: fn(&mut S),
    /// Lines that differ only in spaces should be shown, or no longer.
    pub ignore_space: fn(&mut S, bool),
    /// Whether some of what is shown may come from another agent.
    pub shared: fn(&S) -> bool,
    /// Whether files may go back right now.
    pub can_discard: fn(&S) -> bool,
    /// The files at these paths should be as they were before the changes shown, or only a section of the one
    /// file. A renamed file has two.
    pub discard: fn(&mut S, Vec<String>, Option<Section>),
    /// Shows a file as a whole, at this line.
    pub open_file: fn(&mut S, &str, Option<usize>, &mut Tx),
    /// The collected comments should go to the agent.
    pub send: fn(&mut S, &'static Texts),
    /// Whether they are the changes of a thread, with a choice of what to compare and files to open in it.
    pub thread: bool,
    /// Shows the commits that changed the file at this path, where there are commits to show.
    pub file_history: Option<fn(&mut S, &str)>,
}

impl<S> Clone for Access<S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S> Copy for Access<S> {}

/// All changes below a bar with what can be done about them.
pub fn review<S: 'static>(state: &S, look: &Look, access: Access<S>, layer: &mut Vec<El>) -> El {
    let (theme, texts, review) = (&look.theme, look.texts, (access.read)(state));
    let note = |words: &str| placeholder(look, words);
    let comments = review.comments().len();
    let comments = (comments > 0 && access.thread).then(|| comments::bar(comments, look, access.send));
    let pane = col().w_full().h_full().min_w(0.0).child(bar::bar(review, look, access, layer));
    let cut = match &review.found {
        Found::Nothing => {
            return pane.child(note(match review.source() {
                Source::Thread => texts.changes_loading,
                Source::LastTurn => texts.turn_loading,
                Source::Uncommitted => texts.uncommitted_loading,
                Source::Commit(_) => texts.commit_loading,
            }));
        }
        Found::NoRepository => {
            let reason = match review.source() {
                Source::Thread | Source::Uncommitted => texts.no_repository,
                Source::LastTurn => texts.turn_not_kept,
                Source::Commit(_) => texts.commit_gone,
            };
            return pane.child(note(reason)).children(comments);
        }
        Found::Changes(_) if review.diff.files().is_empty() => {
            return pane.child(note(texts.diff_nothing)).children(comments);
        }
        Found::Changes(changes) => changes.cut,
    };
    head::menu(review, look, access, (access.can_discard)(state), layer);
    let said = |key: &'static str, words: &'static str| {
        row()
            .key(key)
            .w_full()
            .px(16.0)
            .py(8.0)
            // As wide as the row and no wider, or it goes on past the edge of the pane instead of in a new line.
            .child(text(words).font(font::SMALL).color(theme.muted).wrap().w(0.0).grow(1.0))
    };
    let files = col()
        .key("files")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .on_layout(move |state: &mut S, [_, _, wide, _]| (access.write)(state).wide = wide)
        .child(list(state, look, access));
    pane.children(find::bar(review, look, access))
        .children((access.shared)(state).then(|| said("shared", texts.changes_shared)))
        .child(files)
        .children(cut.then(|| said("cut", texts.changes_cut)))
        .children(comments)
}

/// The files with their lines, as far as they are in sight.
fn list<S: 'static>(state: &S, look: &Look, access: Access<S>) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let (rows, headers) = (look.clone(), look.clone());
    let paper = Paper::new(look, (access.read)(state));
    let along = (access.read)(state).along.0.clone();
    DiffView::new(
        move |state: &S| &(access.read)(state).diff,
        move |state: &mut S| &mut (access.write)(state).diff,
    )
    .key("changes")
    .look(theme.diff)
    .syntax_theme(theme.syntax)
    .header_height(head::HIGH)
    .on_scroll_offset(move |at| {
        along.set([-at.offset[0], 0.0]);
    })
    .decorate_row(move |state: &S, row, el| {
        let review = (access.read)(state);
        match row.kind {
            DiffRowKind::Line => {
                let line = lines::line(review, row, &rows, &paper, access);
                match comments::notes(review, row, &rows, &paper, access) {
                    Some(notes) => col().w_full().child(line).child(notes),
                    None => line,
                }
            }
            DiffRowKind::Gap(gap) => gaps::gap(review, row.file, gap, &rows, &paper, access),
            _ => el,
        }
    })
    // The buttons of the rows do this for the pointer, and this is for the keys.
    .on_comment(move |state: &mut S, lines, tx| (access.write)(state).comment_on(lines, tx))
    .file_header(move |state: &S, file, closed| {
        head::head((access.read)(state), file, closed, &headers, access, (access.can_discard)(state))
    })
    .labels(move |label| {
        Some(match label {
            DiffLabel::CommentLine => texts.comment_lines.into(),
            DiffLabel::List => texts.changes.into(),
            DiffLabel::NoNewlineAtEndOfFile => texts.no_newline.into(),
            DiffLabel::BinaryFile => texts.binary_file.into(),
            DiffLabel::MovedWithoutChanges => texts.only_moved.into(),
            DiffLabel::ModeChanged => texts.mode_changed.into(),
            DiffLabel::EmptyFile => texts.empty_file.into(),
            DiffLabel::NoChanges => texts.no_changes.into(),
            DiffLabel::FileStatus(FileStatus::Added) => texts.file_added.into(),
            DiffLabel::FileStatus(FileStatus::Deleted) => texts.file_deleted.into(),
            DiffLabel::FileStatus(FileStatus::Renamed) => texts.file_renamed.into(),
            _ => return None,
        })
    })
    .build(state, &theme.kit)
}

/// Changes that are only looked at, as high as they are.
pub fn still<S: 'static>(
    state: &S,
    look: &Look,
    read: fn(&S) -> &Review,
    write: fn(&mut S) -> &mut Review,
) -> El {
    let (theme, header) = (&look.theme, look.clone());
    DiffView::new(move |state: &S| &read(state).diff, move |state: &mut S| &mut write(state).diff)
        .key("changes")
        .look(theme.diff)
        .syntax_theme(theme.syntax)
        .header_height(size::BLOCK_HEADER)
        .whole(true)
        .sticky_headers(false)
        .file_header(move |state: &S, file, _| {
            read(state).diff.files().get(file).map_or_else(row, |it| {
                let (sign, ink, said) = head::status(it.status, &header);
                row()
                    .w_full()
                    .h_full()
                    .px(12.0)
                    .gap(8.0)
                    .center_y()
                    .fill(header.theme.code)
                    .child(rune::icon(sign, 16.0).key("status").color(ink).label(said))
                    .child(text(it.path().to_owned()).font(font::SMALL).color(header.theme.text).truncate())
                    .child(spacer())
                    .child(head::sums(&header, it.additions(), it.deletions()))
            })
        })
        .build(state, &theme.kit)
}
