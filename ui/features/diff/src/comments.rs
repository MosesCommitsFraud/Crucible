//! Notes on changed lines. They are collected and go to the agent together.

use crucible_kit::{Look, Texts, button, icon_button};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, TextEdit, Tx, col, row, spacer, text};
use rune_kit::TextArea;
use rune_kit::diff::{Annotation, DiffState, LineRange, LineRef, Side};
use serde::{Deserialize, Serialize};

use crate::Review;
use crate::view::Access;

const FIELD: &str = "comment-field";
const WRITING: &str = "writing";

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
        let lines = match it.from == it.to {
            true => format!("{} {}", texts.line, it.from),
            false => format!("{} {}–{}", texts.lines, it.from, it.to),
        };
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

    /// Puts every comment below its lines again.
    pub(crate) fn annotate(&mut self) {
        let edited = self.writing.as_ref().and_then(|it| it.place);
        let comments = self.comments.iter().enumerate().filter(|it| Some(it.0) != edited);
        let mut found: Vec<_> =
            comments.filter_map(|(place, it)| it.annotation(&self.diff, &place.to_string())).collect();
        found.extend(self.writing.as_ref().and_then(|it| it.comment.annotation(&self.diff, WRITING)));
        self.diff.set_annotations(found);
    }

    pub(crate) fn comment_on(&mut self, lines: LineRange, tx: &mut Tx) {
        // Whatever was written elsewhere counts.
        self.finish();
        if let Some(comment) = Comment::on(&self.diff, lines) {
            self.writing = Some(Writing { comment, place: None, field: TextEdit::new("") });
            self.diff.set_selection(None);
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

    fn field(&mut self) -> &mut TextEdit {
        match &mut self.writing {
            Some(writing) => &mut writing.field,
            None => &mut self.nothing,
        }
    }
}

/// The comment, or the field for the one that is being written.
pub(crate) fn note<S: 'static>(review: &Review, id: &str, look: &Look, access: Access<S>) -> El {
    let theme = &look.theme;
    let frame = |inside: El| {
        // As wide as it reads well, however long the lines of code are.
        row().w_full().px(12.0).py(8.0).fill(theme.card).child(
            inside
                .w_full()
                .max_w(560.0)
                .shrink()
                .radius(size::CONTROL_RADIUS)
                .border(1.0, theme.line)
                .fill(theme.card),
        )
    };
    if id == WRITING {
        return review.writing.as_ref().map_or_else(row, |it| frame(field(&it.field, look, access)));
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
        .grow(1.0)
        .shrink()
        .py(5.0);
    let edit = move |state: &mut S, tx: &mut Tx| (access.write)(state).edit(place, tx);
    let remove = icon_button(look, &icons::X, look.texts.remove)
        .key("remove")
        .on_press(move |state: &mut S| (access.write)(state).remove(place));
    let comment = row()
        .key(format!("comment-{place}"))
        .pl(12.0)
        .pr(4.0)
        .py(4.0)
        .gap(8.0)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{}: {}", look.texts.edit, comment.text))
        .focusable(true)
        .on_press(edit)
        .child(col().key("body").grow(1.0).shrink().pt(5.0).children(changed).child(said.pt(0.0)))
        .child(remove);
    frame(comment)
}

fn field<S: 'static>(field: &TextEdit, look: &Look, access: Access<S>) -> El {
    let texts = look.texts;
    let write = access.write;
    let input = TextArea::new(field)
        .plain()
        .label(texts.comment)
        .placeholder(texts.comment_hint)
        .auto_grow(2, 10)
        .width(None)
        .on_edit(move |state: &mut S| write(state).field())
        .on_submit(move |state: &mut S, _| write(state).finish())
        .build(&look.theme.kit)
        .key(FIELD);
    let ready = !field.text.trim().is_empty();
    let actions = row()
        .key("actions")
        .w_full()
        .gap(4.0)
        .child(spacer())
        .child(
            button(look, texts.discard, false, true, move |state: &mut S| write(state).cancel())
                .key("discard"),
        )
        .child(
            button(look, texts.comment, true, ready, move |state: &mut S| write(state).finish())
                .key("finish"),
        );
    col()
        .key("write")
        .px(8.0)
        .pt(6.0)
        .pb(8.0)
        .gap(4.0)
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
        review.comment_on(lines, &mut Tx::default());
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
        // Nothing was written, so nothing remains.
        write(&mut review, lines(Side::New, 2, 2), "  ");
        review.finish();
        assert!(review.comments().is_empty() && review.diff.annotations().is_empty());
    }
}
