//! What a press of the other button on a terminal offers.

use crucible_kit::Look;
use rune::{El, PointerPress, Tx, el};
use rune_kit::{MenuItem, context_menu};

use crate::view::{Access, SCREEN, paste};

/// Draws the menu, if it is open.
pub fn menu<S: 'static>(state: &S, look: &Look, access: Access<S>, layer: &mut Vec<El>) {
    let Some(pane) = (access.read)(state) else { return };
    let Some(at): Option<PointerPress> = pane.menu else { return };
    let (texts, write) = (look.texts, access.write);
    let close = move |state: &mut S| {
        if let Some(pane) = write(state) {
            pane.menu = None;
        }
    };
    // Whatever it does, the keyboard goes back to the terminal.
    let item = |name: &str, key: &str, on: bool, act: fn(&mut S, Access<S>, &mut Tx)| {
        MenuItem::new(name).key(key).disabled(!on).on_select_tx(move |state: &mut S, tx: &mut Tx| {
            close(state);
            tx.focus_when_shown_in(access.key, SCREEN, false);
            act(state, access, tx);
        })
    };
    let selected = pane.selected().is_some();
    context_menu("terminal-menu", el(), Some(at))
        .label(texts.terminal)
        .on_close(close)
        .item(item(texts.add_to_chat, "add-to-chat", selected, |state, access, tx| {
            if let Some(words) = (access.read)(state).and_then(crate::Pane::selected) {
                (access.quote)(state, words, tx);
            }
        }))
        .item(item(texts.copy, "copy", selected, |state, access, tx| {
            if let Some(words) = (access.read)(state).and_then(crate::Pane::selected) {
                tx.copy(words);
            }
        }))
        .item(item(texts.paste, "paste", true, |_, access, tx| paste(access.write, tx)))
        .item(item(texts.select_everything, "select-all", true, |state, access, _| {
            if let Some(pane) = (access.write)(state) {
                pane.shared.with(crucible_term::Screen::select_all);
            }
        }))
        .item(item(texts.to_latest, "to-latest", true, |state, access, _| {
            if let Some(pane) = (access.write)(state) {
                pane.shared.with(crucible_term::Screen::scroll_to_end);
            }
        }))
        .build_overlay(&look.theme.kit, layer);
}
