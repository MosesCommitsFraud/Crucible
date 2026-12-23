//! Notes on changed lines. They are collected and go to the agent together.

use crucible_kit::{Button, Kind, Look, Size, Texts, button, well};
use crucible_theme::{font, icons};
use rune::{Cursor, El, KeyEvent, TextEdit, TextStyle, Tx, col, el, icon, row, spacer, text};
use rune_kit::TextArea;
use rune_kit::diff::{Annotation, DiffRowMeta, DiffState, LineRange, LineRef, Side};
use serde::{Deserialize, Serialize};

use crate::Review;
use crate::rows::Paper;
use crate::view::Access;

/// The field for a comment on lines.
pub const FIELD: &str = "comment-field";
const WRITING: &str = "writing";
/// Before what a talk is known by, so that it is not taken for the place of a comment.
const TALK: &str = "talk-";

/// What the user thinks of some lines. Says everything the agent needs, because the changes may have moved on
/// until it is sent.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Comment {
    pub path: String,
    /// The lines were removed, so their numbers are those from before.
    pub removed: bool,
    pub from: u32,
    pub to: u32,
    pub code: String,
    pub text: String,
}

impl Comment {
    fn on(diff: &DiffState, lines: LineRange) -> Option<Self> {
        let (mut start, mut end) = (lines.start, lines.end);
        if start.side != end.side {
            // What is there now says more than what was there before.
            start = if start.side == Side::New { start } else { end };
            end = start;
        }
        let (from, to) = (start.line.min(end.line), start.line.max(end.line));
        let code = (from..=to).filter_map(|it| diff.line_text(lines.file, LineRef::new(start.side, it)));
        Some(Self {
            path: diff.files().get(lines.file)?.path().to_owned(),
            removed: start.side == Side::Old,
            from,
            to,
            code: code.map(|it| it.trim_end_matches(['\r', '\n'])).collect::<Vec<_>>().join("\n"),
            text: String::new(),
        })
    }

    /// Which lines they are, such as `lines 2–3`.
    pub fn lines(&self, texts: &Texts) -> String {
        match self.from == self.to {
            true => format!("{} {}", texts.line, self.from),
            false => format!("{} {}–{}", texts.lines, self.from, self.to),
        }
    }

    /// Whether its lines say something else now than when it was written, or are no longer among the changes.
    /// Where its whole file no longer differs, it is not shown anyway.
    pub fn changed(&self, diff: &DiffState) -> bool {
        let Some(file) = diff.files().iter().position(|it| it.path() == self.path) else { return false };
        let side = if self.removed { Side::Old } else { Side::New };
        let now: Option<Vec<&str>> = (self.from..=self.to)
            .map(|it| {
                diff.line_text(file, LineRef::new(side, it)).map(|it| it.trim_end_matches(['\r', '\n']))
            })
            .collect();
        now.is_none_or(|it| it.join("\n") != self.code)
    }

    /// Below its last line, if its file still differs.
    fn annotation(&self, diff: &DiffState, id: &str) -> Option<Annotation> {
        let file = diff.files().iter().position(|it| it.path() == self.path)?;
        let side = if self.removed { Side::Old } else { Side::New };
        Some(Annotation::new(file, LineRef::new(side, self.to), id))
    }
}

/// Something that others talk about below a line. What it looks like is up to whoever shows the changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Talk {
    pub id: String,
    pub path: String,
    /// The line was removed, so its number is that from before.
    pub removed: bool,
    pub line: u32,
}

impl Talk {
    fn annotation(&self, diff: &DiffState) -> Option<Annotation> {
        let file = diff.files().iter().position(|it| it.path() == self.path)?;
        let at = LineRef::new(if self.removed { Side::Old } else { Side::New }, self.line);
        diff.line_text(file, at)?;
        Some(Annotation::new(file, at, format!("{TALK}{}", self.id)))
    }
}

/// The comment that is being written, and which one it was before.
pub(crate) struct Writing {
    comment: Comment,
    place: Option<usize>,
    field: TextEdit,
}

/// One message with all comments, in the order they were made.
pub fn message(comments: &[Comment], texts: &Texts) -> String {
    marked(comments, |_| false, texts)
}

/// The same, and says of those that `changed` names that their lines are no longer as quoted.
fn marked(comments: &[Comment], changed: impl Fn(&Comment) -> bool, texts: &Texts) -> String {
    let mut message = texts.comments_lead.to_owned();
    for it in comments {
        let lines = it.lines(texts);
        let before = match (it.removed, changed(it)) {
            (false, false) => String::new(),
            (true, false) => format!(" ({})", texts.before),
            (false, true) => format!(" ({})", texts.changed_since),
            (true, true) => format!(" ({}, {})", texts.before, texts.changed_since),
        };
        // Longer than any fence within the code.
        let longest = it.code.split(|it| it != '`').map(str::len).max().unwrap_or(0);
        let fence = "`".repeat(longest.max(2) + 1);
        let (path, code, text) = (&it.path, &it.code, &it.text);
        message.push_str(&format!("\n\n`{path}`, {lines}{before}:\n\n{fence}\n{code}\n{fence}\n\n{text}"));
    }
    message
}

impl Review {
    /// All comments as one message, as [`message`] makes it, and says which lines have changed since.
    pub fn message(&self, texts: &Texts) -> String {
        marked(&self.comments(), |it| it.changed(&self.diff), texts)
    }

    /// Everything that was written and not sent, also what is still being written.
    pub fn comments(&self) -> Vec<Comment> {
        let mut comments = self.comments.clone();
        if let Some(writing) = self.writing.as_ref().filter(|it| !it.field.text.trim().is_empty()) {
            let comment = Comment { text: writing.field.text.trim().to_owned(), ..writing.comment.clone() };
            match writing.place.and_then(|it| comments.get_mut(it)) {
                Some(old) => *old = comment,
                None => comments.push(comment),
            }
        }
        comments
    }

    pub fn set_comments(&mut self, comments: Vec<Comment>) {
        self.comments = comments;
        self.writing = None;
        self.annotate();
    }

    pub fn set_talks(&mut self, talks: Vec<Talk>) {
        if self.talks != talks {
            self.talks = talks;
            self.annotate();
        }
    }

    /// Whether the line of this talk is among the changes.
    pub fn places(&self, talk: &str) -> bool {
        self.talks.iter().any(|it| it.id == talk && it.annotation(&self.diff).is_some())
    }

    /// Puts every comment below its lines again.
    pub(crate) fn annotate(&mut self) {
        let mut found: Vec<_> = self.talks.iter().filter_map(|it| it.annotation(&self.diff)).collect();
        found.extend(self.placed(&self.diff));
        self.diff.set_annotations(found);
        for it in 0..self.pieces.len() {
            let diff = &self.pieces[it].review.diff;
            let mut found = self.placed(diff);
            // An excerpt has only some of the lines.
            found.retain(|it| diff.line_text(it.file, it.at).is_some());
            self.pieces[it].review.diff.set_annotations(found);
        }
    }

    fn placed(&self, diff: &DiffState) -> Vec<Annotation> {
        let edited = self.writing.as_ref().and_then(|it| it.place);
        let comments = self.comments.iter().enumerate().filter(|it| Some(it.0) != edited);
        let mut found: Vec<_> =
            comments.filter_map(|(place, it)| it.annotation(diff, &place.to_string())).collect();
        found.extend(self.writing.as_ref().and_then(|it| it.comment.annotation(diff, WRITING)));
        found
    }

    /// The lines are those of a piece, if one is given.
    pub(crate) fn comment_on(&mut self, piece: Option<usize>, lines: LineRange, tx: &mut Tx) {
        // Whatever was written elsewhere counts.
        self.finish();
        let diff = match piece.and_then(|it| self.pieces.get_mut(it)) {
            Some(it) => &mut it.review.diff,
            None => &mut self.diff,
        };
        if let Some(comment) = Comment::on(diff, lines) {
            diff.set_selection(None);
            self.writing = Some(Writing { comment, place: None, field: TextEdit::new("") });
            self.annotate();
            tx.focus_when_shown(FIELD, false);
        }
    }

    fn edit(&mut self, place: usize, tx: &mut Tx) {
        self.finish();
        if let Some(comment) = self.comments.get(place).cloned() {
            let field = TextEdit::new(&comment.text);
            self.writing = Some(Writing { comment, place: Some(place), field });
            self.annotate();
            tx.focus_when_shown(FIELD, false);
        }
    }

    fn finish(&mut self) {
        self.set_comments(self.comments());
    }

    /// The new comment as it is, also without words, to be put elsewhere.
    fn take_written(&mut self) -> Option<Comment> {
        let Writing { comment, field, .. } = self.writing.take()?;
        self.annotate();
        Some(Comment { text: field.text.trim().to_owned(), ..comment })
    }

    fn cancel(&mut self) {
        self.writing = None;
        self.annotate();
    }

    fn remove(&mut self, place: usize) {
        self.finish();
        if place < self.comments.len() {
            self.comments.remove(place);
            self.annotate();
        }
    }

    /// The comment that is being written.
    pub fn written(&self) -> Option<&TextEdit> {
        self.writing.as_ref().map(|it| &it.field)
    }

    pub fn written_mut(&mut self) -> Option<&mut TextEdit> {
        self.writing.as_mut().map(|it| &mut it.field)
    }

    fn field(&mut self) -> &mut TextEdit {
        match &mut self.writing {
            Some(writing) => &mut writing.field,
            None => &mut self.nothing,
        }
    }
}

/// What was said about the lines of a row, and the field for what is being written there. `review` has the row, and
/// the comments belong to the whole.
pub(crate) fn notes<S: 'static>(
    state: &S,
    review: &Review,
    row_: DiffRowMeta,
    look: &Look,
    paper: &Paper,
    access: Access<S>,
) -> Option<El> {
    let of = |side: Side, number: Option<u32>| {
        let at = LineRef::new(side, number?);
        let own = review.diff.annotations().iter().filter(|it| it.file == row_.file && it.at == at);
        let own = own.map(|it| match (it.id.strip_prefix(TALK), access.talk) {
            (Some(id), Some(talk)) => talk(state, id, look),
            _ => note(state, &it.id, look, access),
        });
        let notes = own.collect::<Vec<_>>();
        (!notes.is_empty()).then(|| col().key(if side == Side::Old { "old" } else { "new" }).children(notes))
    };
    let (old, new) = (of(Side::Old, row_.old_line), of(Side::New, row_.new_line));
    if old.is_none() && new.is_none() {
        return None;
    }
    let below = row().key("notes").w_full().items_start();
    let below = if review.is_split() && review.diff.single_column(row_.file).is_none() {
        let half = |it: Option<El>| it.unwrap_or_else(col).w(0.0).grow(1.0);
        below.gap(2.0).child(half(old)).child(half(new))
    } else {
        below.child(col().key("all").w(0.0).grow(1.0).children(old).children(new))
    };
    Some(if paper.wide > 0.0 { below.w(paper.wide).sticky_left(0.0) } else { below })
}

/// The comment, or the field for the one that is being written.
fn note<S: 'static>(state: &S, id: &str, look: &Look, access: Access<S>) -> El {
    let review = (access.read)(state);
    let (theme, t) = (&look.theme, &look.theme.t);
    if id == WRITING {
        return review.writing.as_ref().map_or_else(row, |it| {
            let quotes =
                it.place.is_none() && !it.comment.code.trim().is_empty() && (access.can_quote)(state);
            field(&it.field, quotes, look, access)
        });
    }
    let found = id.parse().ok().and_then(|place: usize| Some((place, review.comments.get(place)?)));
    let Some((place, comment)) = found else { return row() };
    let changed = comment.changed(&review.diff).then(|| {
        text(look.texts.comment_changed).key("changed").font(font::SMALL).color(theme.attention).wrap()
    });
    let said = text(comment.text.clone())
        .key("text")
        .font(font::UI)
        .color(theme.text)
        .wrap()
        .wrap_anywhere()
        .selectable(true);
    let edit = move |state: &mut S, tx: &mut Tx| (access.write)(state).edit(place, tx);
    let remove = Button::sign(&icons::TRASH_2, look.texts.delete_comment)
        .kind(Kind::GhostMuted)
        .size(Size::Xs)
        .build(look, move |state: &mut S| (access.write)(state).remove(place))
        .key("remove")
        .group_opacity(0.0, 1.0);
    row()
        .key(format!("comment-{place}"))
        .w_full()
        .px(12.0)
        .py(10.0)
        .gap(10.0)
        .items_start()
        .fill(theme.shades.ground)
        .child(el().key("ground").absolute(0.0, 0.0).w_full().h_full().fill(t.primary.alpha(0.045)))
        .child(el().key("edge").absolute(0.0, 0.0).w(2.0).h_full().fill(t.primary.alpha(0.55)))
        .hover_group()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{}: {}", look.texts.edit, comment.text))
        .focusable(true)
        .on_press(edit)
        .child(
            row()
                .key("sign")
                .h(20.0)
                .center_y()
                .child(icon(&icons::MESSAGE_CIRCLE, 14.0).color(t.primary.alpha(0.7)).a11y_hidden()),
        )
        .child(col().key("body").w(0.0).grow(1.0).children(changed).child(said))
        .child(remove)
}

/// With `quotes` the lines can go straight into the message.
fn field<S: 'static>(field: &TextEdit, quotes: bool, look: &Look, access: Access<S>) -> El {
    let (theme, texts, write) = (&look.theme, look.texts, access.write);
    let input = TextArea::new(field)
        .plain()
        .label(texts.comment)
        .placeholder(texts.comment_hint)
        .auto_grow(2, 10)
        .width(None)
        .return_inserts_newline(true)
        .on_edit(move |state: &mut S| write(state).field())
        .on_submit(move |state: &mut S, _| write(state).finish())
        .on_key_preview(move |state: &mut S, key: &KeyEvent, _: &mut Tx| {
            access.typed.is_some_and(|typed| typed(state, key))
        })
        .build(&theme.kit)
        .key(FIELD);
    let ring = theme.t.ring;
    let input = well(look)
        .key("well")
        .w_full()
        .min_h(66.0)
        .items_start()
        .focus_within_ring(3.0, 0.0, ring.alpha(ring.a * 0.24))
        .child(input.w(0.0).grow(1.0));
    let ready = !field.text.trim().is_empty();
    let control = if cfg!(target_os = "macos") { "⌘" } else { texts.key_ctrl };
    let actions = row()
        .key("actions")
        .w_full()
        .gap(6.0)
        .center_y()
        .child(
            text(texts.comment_keys.replace("{}", control))
                .key("keys")
                .font(TextStyle::new(10.0, 400.0).lh(14.0))
                .color(theme.muted)
                .truncate()
                .shrink(),
        )
        .child(spacer())
        .child(
            Button::new(texts.cancel)
                .kind(Kind::GhostMuted)
                .size(Size::Xs)
                .build(look, move |state: &mut S| write(state).cancel())
                .key("discard"),
        )
        .children(quotes.then(|| {
            Button::new(texts.quote_lines)
                .glyph(&icons::QUOTE)
                .kind(Kind::Outline)
                .size(Size::Xs)
                .help(texts.quote_lines_help)
                .build(look, move |state: &mut S, tx: &mut Tx| {
                    if let Some(comment) = write(state).take_written() {
                        (access.quote)(state, comment, texts, tx);
                    }
                })
                .key("quote")
        }))
        .child(
            Button::new(texts.comment)
                .kind(Kind::Main)
                .size(Size::Xs)
                .enabled(ready)
                .build(look, move |state: &mut S| write(state).finish())
                .key("finish"),
        );
    col()
        .key("write")
        .w_full()
        .px(12.0)
        .py(8.0)
        .gap(6.0)
        .fill(theme.shades.ground)
        .child(input)
        .child(actions)
        .on_escape(move |state: &mut S, _| write(state).cancel())
}

/// How many there are, and the button that sends them.
pub(crate) fn bar<S: 'static>(count: usize, look: &Look, send: fn(&mut S, &'static Texts)) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    row()
        .key("comments")
        .w_full()
        .px(16.0)
        .py(8.0)
        .gap(8.0)
        .center_y()
        .border_sides([1.0, 0.0, 0.0, 0.0], theme.line)
        .child(text((look.texts.comments)(count)).key("count").font(font::UI).color(theme.text))
        .child(spacer())
        .child(
            button(look, texts.send_comments, true, true, move |state: &mut S| send(state, texts))
                .key("send"),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crucible_proto::Changes;

    const PATCH: &str =
        "diff --git a/one b/one\n--- a/one\n+++ b/one\n@@ -1,2 +1,3 @@\n same\n-old\n+```\n+new\n";

    fn review() -> Review {
        let mut review = Review::default();
        review.show(Some(Changes { patch: PATCH.into(), cut: false, ..Changes::default() }));
        review
    }

    fn lines(side: Side, from: u32, to: u32) -> LineRange {
        LineRange { file: 0, start: LineRef::new(side, from), end: LineRef::new(side, to) }
    }

    fn write(review: &mut Review, lines: LineRange, text: &str) {
        review.comment_on(None, lines, &mut Tx::default());
        *review.field() = TextEdit::new(text);
    }

    #[test]
    fn comments_are_collected_and_sent_with_their_lines() {
        let mut review = review();
        // Chosen from the bottom up.
        write(&mut review, lines(Side::New, 3, 2), "Why?");
        write(&mut review, lines(Side::Old, 2, 2), " Keep it ");
        assert_eq!(review.comments().len(), 2);
        assert_eq!(review.diff.annotations().len(), 2);
        let text = message(&review.comments(), Texts::of(None));
        assert!(text.contains("`one`, lines 2–3:\n\n````\n```\nnew\n````\n\nWhy?"), "{text}");
        assert!(text.contains("`one`, line 2 (before):\n\n```\nold\n```\n\nKeep it"), "{text}");
    }

    #[test]
    fn a_comment_outlives_the_lines_it_is_about() {
        let mut review = review();
        write(&mut review, lines(Side::New, 2, 2), "Why?");
        review.show(Some(Changes::default()));
        assert!(review.diff.annotations().is_empty());
        assert_eq!(review.comments()[0].code, "```");
        review.show(Some(Changes { patch: PATCH.into(), cut: false, ..Changes::default() }));
        assert_eq!(review.diff.annotations().len(), 1);
    }

    #[test]
    fn a_comment_on_lines_that_changed_since_says_so() {
        let mut review = review();
        write(&mut review, lines(Side::New, 3, 3), "Why?");
        review.finish();
        assert!(!review.comments()[0].changed(&review.diff));
        assert!(!review.message(Texts::of(None)).contains("changed since"));
        // The agent wrote something else there.
        let later = PATCH.replace("+new", "+newer");
        review.show(Some(Changes { patch: later, cut: false, ..Changes::default() }));
        assert!(review.comments()[0].changed(&review.diff));
        let text = review.message(Texts::of(None));
        assert!(text.contains("`one`, line 3 (changed since):\n\n```\nnew\n```"), "{text}");
        // Its lines are no longer among the changes.
        let shorter = "diff --git a/one b/one\n--- a/one\n+++ b/one\n@@ -1,2 +1,2 @@\n same\n-old\n+```\n";
        review.show(Some(Changes { patch: shorter.into(), cut: false, ..Changes::default() }));
        assert!(review.comments()[0].changed(&review.diff));
        // Without its file there is nothing to compare, and nothing is shown.
        review.show(Some(Changes::default()));
        assert!(!review.comments()[0].changed(&review.diff));
    }

    #[test]
    fn editing_replaces_a_comment_and_discarding_keeps_it() {
        let mut review = review();
        write(&mut review, lines(Side::New, 2, 2), "Why?");
        review.finish();
        review.edit(0, &mut Tx::default());
        *review.field() = TextEdit::new("How?");
        assert_eq!(review.comments()[0].text, "How?");
        review.cancel();
        assert_eq!(review.comments()[0].text, "Why?");
        review.remove(0);
        assert!(review.comments().is_empty());
        // What goes elsewhere does not stay here, with or without words.
        write(&mut review, lines(Side::Old, 2, 2), "");
        let quoted = review.take_written().unwrap();
        assert_eq!((quoted.code.as_str(), quoted.text.as_str(), quoted.removed), ("old", "", true));
        assert!(review.writing.is_none() && review.diff.annotations().is_empty());
        // Nothing was written, so nothing remains.
        write(&mut review, lines(Side::New, 2, 2), "  ");
        review.finish();
        assert!(review.comments().is_empty() && review.diff.annotations().is_empty());
    }
}
