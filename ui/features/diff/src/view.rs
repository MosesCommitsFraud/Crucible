use crucible_kit::{Button, Kind, Look, Size, Texts, explorer, placeholder};
use crucible_proto::Section;
use crucible_theme::{font, size};
use rune::{El, KeyEvent, Tx, col, row, spacer, text};
use rune_kit::diff::{DiffLabel, DiffRowKind, DiffView, FileStatus};

use crate::rows::{Paper, gaps, lines};
use crate::{Comment, Found, Review, Scopes, Source, bar, comments, find, head, pieces, tree};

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
    /// Puts the lines of a comment that is being written into the message, with what was written so far.
    pub quote: fn(&mut S, Comment, &'static Texts, &mut Tx),
    /// Whether there is a message to put them into.
    pub can_quote: fn(&S) -> bool,
    /// Whether they are the changes of a thread, with a choice of what to compare and files to open in it.
    pub thread: bool,
    /// Shows the commits that changed the file at this path, where there are commits to show.
    pub file_history: Option<fn(&mut S, &str)>,
    /// What stands first in the bar, for changes that are chosen otherwise. The bar has an edge below then.
    pub start: Option<Start<S>>,
    /// What else can be shown, and what it is compared to, if that is up to the user.
    pub scopes: Option<Scopes<S>>,
    /// Whether something can be written about lines.
    pub can_comment: bool,
    /// Only this one of the [pieces](Review::set_pieces) is shown.
    pub piece: Option<usize>,
    /// Draws a [`Talk`](crate::Talk) below its line.
    pub talk: Option<fn(&S, &str, &Look) -> El>,
    /// The user marked the file at this path as viewed, or as not viewed.
    pub ticked: Option<fn(&mut S, &str, bool)>,
    /// A key goes to the field for a comment. Whether it was for something else, such as a list of names.
    pub typed: Option<fn(&mut S, &KeyEvent) -> bool>,
    /// What stands between the bar and the files.
    pub above: Option<Above<S>>,
    /// Asks for the file at this path as a whole, where only the lines around the changes are there. It goes to
    /// [`Review::set_text`].
    pub fetch: Option<fn(&mut S, &str)>,
}

/// Draws what is above the files, if there is anything.
pub type Above<S> = fn(&S, &Look, &mut Vec<El>) -> Option<El>;

/// Draws the start of the bar.
pub type Start<S> = fn(&S, &Look, &mut Vec<El>) -> El;

impl<S> Clone for Access<S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S> Copy for Access<S> {}

impl<S> Access<S> {
    /// The piece that is shown, or everything. Comments always belong to everything.
    pub(crate) fn shown<'a>(&self, state: &'a S) -> &'a Review {
        let review = (self.read)(state);
        self.piece.and_then(|it| review.pieces.get(it)).map_or(review, |it| &it.review)
    }

    pub(crate) fn shown_mut<'a>(&self, state: &'a mut S) -> &'a mut Review {
        let review = (self.write)(state);
        match self.piece.filter(|it| *it < review.pieces.len()) {
            Some(it) => &mut review.pieces[it].review,
            None => review,
        }
    }
}

/// All changes below a bar with what can be done about them.
pub fn review<S: 'static>(state: &S, look: &Look, access: Access<S>, layer: &mut Vec<El>) -> El {
    let (theme, texts, review) = (&look.theme, look.texts, (access.read)(state));
    let note = |words: &str| placeholder(look, words);
    let comments = review.comments().len();
    let comments = (comments > 0 && access.thread).then(|| comments::bar(comments, look, access.send));
    let above = access.above.and_then(|it| it(state, look, layer));
    let pane = col().w_full().h_full().min_w(0.0).child(bar::bar(state, look, access, layer)).children(above);
    let cut = match &review.found {
        Found::Nothing => {
            return pane.child(note(match review.source() {
                Source::Thread => texts.changes_loading,
                Source::LastTurn | Source::Turn { .. } => texts.turn_loading,
                Source::Uncommitted => texts.uncommitted_loading,
                Source::Commit(_) => texts.commit_loading,
            }));
        }
        Found::NoRepository => {
            let reason = match review.source() {
                Source::Thread | Source::Uncommitted => texts.no_repository,
                Source::LastTurn | Source::Turn { .. } => texts.turn_not_kept,
                Source::Commit(_) => texts.commit_gone,
            };
            return pane.child(note(reason)).children(comments);
        }
        Found::Changes(_) if review.every.is_empty() => {
            return pane.child(note(texts.diff_nothing)).children(comments);
        }
        Found::Changes(_) if review.diff.files().is_empty() && review.tests() > 0 => {
            let said = text((texts.tests_hidden)(review.tests())).font(font::SMALL).color(theme.muted);
            let show = move |state: &mut S| (access.write)(state).hide_tests(false);
            let show = Button::new(texts.show_tests).kind(Kind::Link).size(Size::Xs).build(look, show);
            let note = row()
                .key("hidden")
                .w_full()
                .grow(1.0)
                .gap(8.0)
                .center()
                .child(said)
                .child(show.key("show-tests"));
            return pane.child(note).children(comments);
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
    let room = review.room;
    let files = if review.aside.tree && room > 0.0 {
        let tree = tree::tree(state, look, access);
        explorer(look, room, (review.aside.wide, 0.4), files.h_full(), tree, move |state: &mut S, wide| {
            (access.write)(state).aside.wide = wide;
        })
    } else {
        files
    };
    let files = col()
        .key("both")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .on_layout(move |state: &mut S, [_, _, wide, _]| (access.write)(state).room = wide)
        .child(files);
    pane.children(find::bar(review, look, access))
        .children((access.shared)(state).then(|| said("shared", texts.changes_shared)))
        .child(files)
        .children(cut.then(|| said("cut", texts.changes_cut)))
        .children(comments)
}

/// The files with their lines, as far as they are in sight.
fn list<S: 'static>(state: &S, look: &Look, access: Access<S>) -> El {
    let headers = look.clone();
    lined(state, look, access)
        .header_height(head::HIGH)
        .file_header(move |state: &S, file, closed| {
            head::head(access.shown(state), file, closed, &headers, access, (access.can_discard)(state))
        })
        .build(state, &look.theme.kit)
        .label(look.texts.changes)
}

/// Draws the rows with what was said about them, without the headers of the files.
pub(crate) fn lined<S: 'static>(state: &S, look: &Look, access: Access<S>) -> DiffView<S> {
    let (theme, texts, rows) = (&look.theme, look.texts, look.clone());
    let paper = Paper::new(look, access.shown(state));
    let along = access.shown(state).along.0.clone();
    DiffView::new(
        move |state: &S| &access.shown(state).diff,
        move |state: &mut S| &mut access.shown_mut(state).diff,
    )
    .key("changes")
    .focusable(true)
    .look(theme.diff)
    .syntax_theme(theme.syntax)
    .on_scroll_offset(move |at| {
        along.set([-at.offset[0], 0.0]);
    })
    .decorate_row(move |state: &S, row, el| {
        let review = access.shown(state);
        match row.kind {
            DiffRowKind::Line => {
                let line = lines::line(review, row, &rows, &paper, access);
                let marks = pieces::marks(state, row, &rows, access);
                let notes = comments::notes(state, review, row, &rows, &paper, access);
                let last = lines::last(&review.diff, row);
                let more = last && gaps::may_go_on(review, row.file, access);
                let more = more.then(|| gaps::end(review, row.file, &rows, &paper, access));
                if marks.is_none() && notes.is_none() && more.is_none() {
                    return line;
                }
                // What is said stands right below its line, so the end of the file comes after it.
                let end = if last && more.is_none() { lines::END } else { 0.0 };
                let line = line.key("line").mb(0.0);
                col().w_full().pb(end).child(line).children(marks).children(notes).children(more)
            }
            DiffRowKind::Gap(_) if pieces::is_alone(state, access) => col(),
            DiffRowKind::Gap(gap) => gaps::gap(review, row.file, gap, &rows, &paper, access),
            _ => el,
        }
    })
    // The buttons of the rows do this for the pointer, and this is for the keys.
    .on_comment(move |state: &mut S, lines, tx| {
        if access.can_comment {
            (access.write)(state).comment_on(access.piece, lines, tx);
        }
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
