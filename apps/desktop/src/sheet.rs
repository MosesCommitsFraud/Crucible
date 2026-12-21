//! How a dialog that asks for something is put together: what it is about at its top, and its buttons on a band at
//! its foot. The measures are those of T3 Code, see THIRD_PARTY_NOTICES.md.

use crucible_kit::Look;
use crucible_theme::{font, size};
use rune::{El, KeyEvent, Tx, col, row, text};
use rune_kit::Dialog;

use crate::app::App;

pub struct Sheet<'a> {
    pub key: &'static str,
    pub title: &'a str,
    pub why: &'a str,
    pub width: f32,
    /// What it holds between the two, if anything.
    pub body: Option<El>,
    /// From left to right. They stand at the right.
    pub buttons: Vec<El>,
    pub back: fn(&mut App),
}

impl Sheet<'_> {
    /// Asks before something happens. A press beside it does not close it.
    pub fn ask(self, look: &Look, layer: &mut Vec<El>) {
        let dialog = Dialog::alert(self.key, self.title);
        self.show(dialog, look, layer);
    }

    /// Has something to fill in. `press` hears every key first.
    pub fn fill(self, press: fn(&mut App, &KeyEvent, &mut Tx) -> bool, look: &Look, layer: &mut Vec<El>) {
        let dialog = Dialog::new(self.key, self.title).on_key(press);
        self.show(dialog, look, layer);
    }

    fn show(self, dialog: Dialog, look: &Look, layer: &mut Vec<El>) {
        let t = &look.theme.t;
        let title = text(self.title.to_owned()).key("title").font(font::DIALOG).color(t.foreground);
        let why = text(self.why.to_owned()).key("why").font(font::UI).color(t.muted_foreground);
        let head = col()
            .key("head")
            .w_full()
            .px(24.0)
            .pt(24.0)
            .pb(if self.body.is_some() { 12.0 } else { 24.0 })
            .gap(8.0)
            .child(title.wrap().wrap_anywhere().role("heading"))
            .child(why.wrap().wrap_anywhere().selectable(true));
        let body = self.body.map(|it| it.key("content").w_full().px(24.0).pt(4.0).pb(24.0));
        // The band is closer around its buttons than a dialog is around everything else.
        let buttons = row().key("buttons").w_full().my(-8.0).gap(8.0).justify_end().children(self.buttons);
        dialog
            .header(false)
            .layer_margin(size::DIALOG_MARGIN)
            .open(true)
            .width(self.width)
            .fit()
            .on_close(self.back)
            .child(col().w_full().child(head).children(body))
            .footer(buttons)
            .footer_fill(t.muted.alpha(t.muted.a * 0.72))
            .build(&look.theme.kit, layer);
    }
}
