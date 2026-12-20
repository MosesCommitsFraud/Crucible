//! A question before something happens to files, with a list of those it is about.

use crucible_kit::{Look, button};
use crucible_theme::{font, size};
use rune::{El, ScrollSpec, col, row, spacer, text};
use rune_kit::Dialog;

use crate::app::App;

/// What a button says and does.
type Choice<'a> = (&'a str, fn(&mut App));

pub struct Confirm<'a> {
    pub key: &'static str,
    pub title: &'a str,
    pub why: &'a str,
    pub lines: Vec<El>,
    pub cancel: Choice<'a>,
    /// `None` if there is nothing to do after all.
    pub act: Option<Choice<'a>>,
    /// Whether most people want to go on rather than back.
    pub harmless: bool,
}

impl Confirm<'_> {
    pub fn show(self, look: &Look, layer: &mut Vec<El>) {
        let theme = &look.theme;
        let list = (!self.lines.is_empty()).then(|| {
            col()
                .key("list")
                .w_full()
                .max_h(240.0)
                .px(12.0)
                .py(8.0)
                .gap(4.0)
                .radius(size::CONTROL_RADIUS)
                .border(1.0, theme.line)
                .scroll(ScrollSpec::default())
                .children(self.lines)
        });
        let (go_on, (label, back)) = (self.act.is_some() && self.harmless, self.cancel);
        let cancel = button(look, label, !go_on, true, back).key("cancel");
        let act = self.act.map(|(label, act)| button(look, label, go_on, true, act).key("act"));
        // What most people want is at the end.
        let (first, last) = if go_on { (Some(cancel), act) } else { (act, Some(cancel)) };
        let buttons = row().key("buttons").w_full().gap(8.0).child(spacer()).children(first).children(last);
        let body = col()
            .w_full()
            .gap(16.0)
            .child(text(self.why.to_owned()).key("why").font(font::UI).color(theme.muted).wrap())
            .children(list)
            .child(buttons);
        Dialog::alert(self.key, self.title)
            .layer_margin(size::DIALOG_MARGIN)
            .open(true)
            .width(480.0)
            .fit()
            .body_padded(true)
            .on_close(back)
            .child(body)
            .build(&theme.kit, layer);
    }
}
