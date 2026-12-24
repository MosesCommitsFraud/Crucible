//! Looks for words in what a terminal has shown. The place where the user is, is selected.

use crucible_kit::Look;
use rune::{El, Key, KeyEvent, TextEdit, Tx, col};
use rune_kit::{FindBar, FindBarAppearance};

use crate::Pane;
use crate::view::{Access, SCREEN};

const FIELD: &str = "find-in-terminal";

impl Pane {
    /// Shows the field to look for something, or goes back to it. `key` is the one from [`crate::Access`].
    pub fn find(&mut self, key: &str, tx: &mut Tx) {
        let marked = self.selected().filter(|it| !it.contains('\n'));
        let field = self.finding.get_or_insert_default();
        if let Some(marked) = marked {
            *field = TextEdit::new(marked);
        }
        tx.focus_when_shown_in(key, FIELD, tx.focus_visible());
    }

    /// As if the user had typed this.
    pub fn look_for(&mut self, words: &str) {
        self.finding = Some(TextEdit::new(words));
        self.seek(true, true);
    }

    fn seek(&mut self, back: bool, stay: bool) {
        let Some(field) = &self.finding else { return };
        self.shared.with(|it| it.seek(&field.text, back, stay));
    }
}

pub(crate) fn bar<S: 'static>(
    pane: &Pane,
    look: &Look,
    (current, count): (Option<usize>, usize),
    Access { key, write, .. }: Access<S>,
) -> Option<El> {
    let (texts, field) = (look.texts, pane.finding.as_ref()?);
    let place = match (count, current) {
        _ if field.text.is_empty() => String::new(),
        (0, _) => texts.nothing_found.to_owned(),
        (_, Some(current)) => format!("{} / {count}", current + 1),
        _ => count.to_string(),
    };
    let bar = FindBar::new(field)
        .appearance(FindBarAppearance::Inline)
        .key("finding")
        .input_key(FIELD)
        .label(texts.find_in_terminal)
        .placeholder(texts.find_in_terminal)
        .previous_label(texts.previous_hit)
        .next_label(texts.next_hit)
        .close_label(texts.close)
        .matches(current, count)
        .status_text(place)
        .on_edit_opt(move |state: &mut S| write(state)?.finding.as_mut())
        .on_change(move |state: &mut S, _: &mut Tx| {
            if let Some(pane) = write(state) {
                pane.seek(true, true);
            }
        })
        .on_step(move |state: &mut S, forward, _: &mut Tx| {
            if let Some(pane) = write(state) {
                pane.seek(!forward, false);
            }
        })
        .on_close(move |state: &mut S, tx: &mut Tx| {
            if let Some(pane) = write(state) {
                pane.finding = None;
            }
            tx.focus_in(key, SCREEN, false);
        })
        .build(&look.theme.kit);
    // What is new is at the end, so Enter goes up, unlike in a text that begins at the top.
    let keys = move |state: &mut S, event: &KeyEvent, _: &mut Tx| {
        let Some(pane) = write(state).filter(|_| event.key == Key::Enter) else { return false };
        let writing = pane.finding.as_ref().is_some_and(|it| it.preedit().is_some());
        if !writing {
            pane.seek(!event.mods.shift, false);
        }
        !writing
    };
    Some(col().key("find").w_full().px(4.0).pt(4.0).pb(8.0).on_key_preview(keys).child(bar))
}
