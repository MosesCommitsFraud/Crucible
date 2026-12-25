//! What was done last, at the foot of the list, and the keys that take it back. When these mean the notice and not
//! the text of a field follows DevBench, see tools/licenses.toml.

use crucible_kit::Look;
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Key, KeyEvent, Tx, col, icon, row, text};

use crate::app::{App, Notice};
use crate::shortcuts::Shortcut;

const LINE: f32 = 24.0;

impl App {
    /// Whether the keys take back what was put away last. That is said beside the list.
    pub fn can_undo(&self) -> bool {
        self.page.is_none() && self.list.notice.as_ref().is_some_and(Notice::passes)
    }

    pub fn claims_undo(&self) -> bool {
        self.list.claims && self.sidebar && self.can_undo()
    }

    /// Before a field gets the keys, which would undo what was written there.
    pub fn undo_key(&mut self, key: &KeyEvent, tx: &mut Tx) -> bool {
        if matches!(key.key, Key::Modifier { .. }) {
            return false;
        }
        let means = self.means(key, Shortcut::Undo, tx);
        if tx.key_repeat() {
            return means && self.list.undoing;
        }
        self.list.undoing = means && self.claims_undo() && self.shortcut_key(key, tx);
        self.list.claims &= means;
        self.list.undoing
    }
}

/// What was done last, beside the ways and never over the list.
pub fn notice(notice: &Notice, app: &App, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let several = |one: &str, count: usize| if count > 1 { format!("{one} {count}") } else { one.to_owned() };
    let (said, undo) = match notice {
        Notice::Archived(threads) => (several(texts.archived, threads.len()), true),
        Notice::Settled(threads, _) => (several(texts.settled, threads.len()), true),
        Notice::Snoozed(threads, _) => (several(texts.snoozed, threads.len()), true),
        Notice::Unpinned(threads) => (several(texts.unpinned, threads.len()), true),
        Notice::WorktreeRemoved => (texts.worktree_removed.to_owned(), false),
        Notice::Reverted => (texts.revert_opened.to_owned(), false),
        Notice::Reviewed => (texts.review_submitted.to_owned(), false),
        Notice::ClosedPulls { closed, all } if closed == all => ((texts.closed_pulls)(*all), false),
        Notice::ClosedPulls { closed, all } => {
            let said = texts.closed_some.replacen("{}", &closed.to_string(), 1);
            (said.replacen("{}", &all.to_string(), 1), false)
        }
        Notice::Moved => (texts.moved.to_owned(), false),
        Notice::Restored(..) => (texts.restored.to_owned(), true),
        Notice::Discarded(..) => (texts.discarded.to_owned(), true),
        Notice::Dropped(_) => (texts.draft_discarded.to_owned(), true),
        Notice::NotKept => (texts.turn_not_kept.to_owned(), false),
        Notice::NotQueued { kept } => {
            let then = if *kept { texts.change_kept } else { texts.change_dropped };
            (format!("{}. {then}", texts.not_queued), false)
        }
    };
    let said = if undo { format!("{said},") } else { said };
    let undo = undo.then(|| take_back(notice, app, look));
    let words = text(said.clone()).key("words").font(font::TINY).color(t.sidebar_muted);
    // What does not fit goes to a line of its own, and only the lowest is seen: first the words leave and then
    // those of the button.
    let line = row()
        .key("notice")
        .w_full()
        .gap(4.0)
        .flex_wrap()
        .justify_end()
        .child(row().h(LINE).center_y().child(words.help(said)))
        .children(undo);
    col()
        .key("room")
        .grow(1.0)
        .min_w(0.0)
        .h(LINE)
        .clip_fade(0.0, 0.0, 0.0, 0.0)
        .justify_end()
        .live_region(rune::LiveRegion::Polite)
        .child(line)
}

/// The keys that take it back, or a sign where these have no room. What the keys do not take back says only that.
fn take_back(notice: &Notice, app: &App, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let keys = app.shortcuts.said(Shortcut::Undo, texts).filter(|_| notice.passes());
    let said = keys.map_or_else(|| texts.undo.to_owned(), |it| texts.undo_with.replacen("{}", &it, 1));
    let sign = icon(&icons::UNDO_2, size::ICON).color(t.sidebar_muted).ml(-size::ICON).a11y_hidden();
    let word = text(said.clone()).font(font::TINY).color(t.sidebar_muted).group_color(t.sidebar_foreground);
    let faces = row().w_full().flex_wrap().justify_end();
    let faces = faces.child(row().h(LINE).center_y().child(sign)).child(row().h(LINE).center_y().child(word));
    row()
        .key("undo")
        .h(LINE)
        .min_w(0.0)
        .shrink()
        .clip_fade(0.0, 0.0, 0.0, 0.0)
        .items_start()
        .radius(size::SMALL_RADIUS)
        .hover_group()
        .child(faces)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(said)
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .on_press(|app: &mut App| app.undo())
}
