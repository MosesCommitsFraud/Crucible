//! Looking for words in the shown page.

use crucible_kit::Look;
use crucible_proto::BrowserInput;
use rune::{El, TextEdit, Tx, row};
use rune_kit::{FindBar, FindBarAppearance};

use super::Live;
use crate::app::App;

const FIELD: &str = "page-find";

#[cfg(debug_assertions)]
impl super::Browsing {
    /// As after these words were looked for.
    pub fn finds(&mut self, words: &str, count: u32, at: u32) {
        self.finding = Some(TextEdit::new(words));
        super::lock(&self.live).found = Some((count, at));
    }
}

impl App {
    pub fn find_in_page(&mut self, tx: &mut Tx) {
        self.browser.finding.get_or_insert_with(|| TextEdit::new(""));
        tx.focus_when_shown(FIELD, false);
    }

    fn look_in_page(&mut self, back: bool, on: bool) {
        let words = self.browser.finding.as_ref().map(|it| it.text.to_string()).unwrap_or_default();
        self.browser.send(&BrowserInput::Find { words, back, on });
    }

    fn stop_finding_in_page(&mut self, tx: &mut Tx) {
        self.browser.finding = None;
        self.look_in_page(false, false);
        tx.focus(super::PAGE, false);
    }
}

/// The field above the page.
pub fn bar(app: &App, live: &Live, look: &Look) -> Option<El> {
    let (texts, field) = (look.texts, app.browser.finding.as_ref()?);
    let found = live.found.filter(|_| !field.text.is_empty());
    let said = match found {
        None => String::new(),
        Some((0, _)) => texts.nothing_found.to_owned(),
        // Older daemons do not say where, and nobody knows it for a hit in a frame.
        Some((count, 0)) => count.to_string(),
        Some((count, at)) => format!("{at}/{count}"),
    };
    let bar = FindBar::new(field)
        .appearance(FindBarAppearance::Inline)
        .key("page-finding")
        .input_key(FIELD)
        .label(texts.find_in_page)
        .placeholder(texts.find_in_page)
        .previous_label(texts.previous_hit)
        .next_label(texts.next_hit)
        .close_label(texts.close)
        .matches(None, found.unwrap_or_default().0 as usize)
        .status_text(said)
        .on_edit_opt(|app: &mut App| app.browser.finding.as_mut())
        .on_change(|app: &mut App, _: &mut Tx| app.look_in_page(false, false))
        .on_step(|app: &mut App, forward, _: &mut Tx| app.look_in_page(!forward, true))
        .on_close(App::stop_finding_in_page)
        .build(&look.theme.kit);
    Some(row().key("find-place").w_full().child(bar))
}
