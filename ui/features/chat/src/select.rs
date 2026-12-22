//! What the user selected of an answer, to refer to it.

use crucible_proto::ItemId;
use rune::SelectionChange;

use crate::Chat;
use crate::rows::Row;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selected {
    pub item: ItemId,
    pub text: String,
    /// Which end the pointer let go at, if it was dragged there.
    pub released: Option<End>,
    /// It is not let go yet.
    going: bool,
    pulled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Start,
    End,
}

impl Chat {
    /// What is selected, once the user has let go. It has to be in one answer that is all there.
    pub fn selected(&self) -> Option<&Selected> {
        self.selected.as_ref().filter(|it| !it.going)
    }

    pub fn unselect(&mut self) {
        self.selected = None;
    }

    /// Returns whether there is anything new to draw.
    pub(crate) fn selects(&mut self, change: &SelectionChange) -> bool {
        let before = self.selected.take();
        self.selected = change.selection().and_then(|it| {
            let mut paths = it.texts().iter().filter(|it| it.is_selected()).map(|it| it.path());
            let first = paths.next()?;
            let item = self.rows.iter().find_map(|row| match row {
                Row::Answer(id) if holds(first, *id) => Some(*id),
                _ => None,
            })?;
            let text = it.text().trim();
            let one = paths.all(|it| holds(it, item));
            // A press that selects a word at once was not dragged, and the next one may follow at the same place.
            let known = before.as_ref().filter(|it| it.item == item);
            let pulled = known.is_some_and(|it| it.going && (it.pulled || it.text != text));
            let end = if it.backward() { End::Start } else { End::End };
            let going = change.dragging();
            (one && !text.is_empty()).then(|| Selected {
                item,
                text: text.to_owned(),
                released: (pulled && !going).then_some(end),
                going,
                pulled,
            })
        });
        let shown = |it: &Option<Selected>| it.as_ref().filter(|it| !it.going).cloned();
        shown(&before) != shown(&self.selected)
    }
}

fn holds(path: &str, item: ItemId) -> bool {
    path.split('/').any(|it| it == item.to_string())
}
