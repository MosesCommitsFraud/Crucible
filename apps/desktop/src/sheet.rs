//! How a dialog that asks for something is put together: what it is about at its top, and its buttons on a band at
//! its foot. The measures are those of T3 Code, see THIRD_PARTY_NOTICES.md.

use crucible_kit::{Button, Kind, Look};
use crucible_theme::{font, icons, size};
use rune::{Color, El, KeyEvent, ScrollSpec, Transition, Tx, col, row, text};
use rune_kit::Dialog;

use crate::app::App;

/// Opens a dialog. What is behind it blurs, as it does behind the settings.
pub fn over(dialog: Dialog, look: &Look, layer: &mut Vec<El>) {
    let mut own = Vec::new();
    dialog.build(&look.theme.kit, &mut own);
    let mut own = own.into_iter();
    layer.extend(own.next().map(|it| it.backdrop_blur(4.0).transition(Transition::opacity())));
    layer.extend(own);
}

pub struct Sheet<'a> {
    pub key: &'static str,
    pub title: &'a str,
    /// May be empty.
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

    /// The same with a sign before the title.
    pub fn fill_signed(
        self,
        sign: El,
        press: fn(&mut App, &KeyEvent, &mut Tx) -> bool,
        look: &Look,
        layer: &mut Vec<El>,
    ) {
        let dialog = Dialog::new(self.key, self.title).on_key(press);
        let head = self.head_with(Some(sign), self.body.is_some(), look);
        self.show_below(head, dialog, look, layer);
    }

    /// Like [`Sheet::fill`], but its buttons stand below everything else without a band. They are smaller then.
    pub fn bare(self, look: &Look, layer: &mut Vec<El>) {
        let dialog = Dialog::new(self.key, self.title);
        self.low(dialog, None, look, layer);
    }

    /// The same, but a press beside it does not close it.
    pub fn kept(self, look: &Look, layer: &mut Vec<El>) {
        let dialog = Dialog::new(self.key, self.title).click_outside(false);
        self.low(dialog, None, look, layer);
    }

    /// Like [`Sheet::bare`], and a sign at its corner closes it.
    pub fn closable(self, look: &Look, layer: &mut Vec<El>) {
        let close = self.sign(look);
        let dialog = Dialog::new(self.key, self.title);
        self.low(dialog, Some(close), look, layer);
    }

    fn sign(&self, look: &Look) -> El {
        let close = Button::sign(&icons::X, look.texts.close).kind(Kind::GhostMuted).build(look, self.back);
        // Where the window is too narrow for the dialog, the corner is further left.
        row().key("corner").absolute(0.0, 9.0).w_full().pr(13.0).justify_end().child(close.key("close"))
    }

    fn low(mut self, dialog: Dialog, close: Option<El>, look: &Look, layer: &mut Vec<El>) {
        let buttons = row().key("buttons").w_full().px(24.0).py(16.0).gap(8.0).justify_end().flex_wrap();
        let buttons = buttons.children(std::mem::take(&mut self.buttons));
        let body = self.body.take().map(|it| it.key("content").w_full().px(24.0).pt(4.0).pb(4.0));
        let head = self.head(body.is_some(), look);
        // In a window too low for all of it, what is asked for scrolls between the two.
        let part =
            |it| col().key("part").w_full().shrink().min_h(0.0).scroll(ScrollSpec::default()).child(it);
        let content = col().w_full().shrink().min_h(0.0).child(head).children(body.map(part)).child(buttons);
        let content = content.children(close);
        over(self.frame(dialog).child(content), look, layer);
    }

    /// Has more to fill in than may fit: the head stays while the rest scrolls, and a sign at its corner closes it.
    pub fn long(mut self, look: &Look, layer: &mut Vec<El>) {
        let close = self.sign(look);
        let body = self.body.take().map(|it| it.key("content").w_full().px(24.0).pt(4.0).pb(24.0));
        let scrolls = col().key("scrolls").w_full().shrink().min_h(0.0).scroll(ScrollSpec::default());
        let head = self.head(true, look);
        let content =
            col().w_full().shrink().min_h(0.0).child(head).child(scrolls.children(body)).child(close);
        let dialog = self.frame(Dialog::new(self.key, self.title)).body_scrollable(false).child(content);
        let dialog = if self.buttons.is_empty() { dialog } else { self.with_band(dialog, look) };
        over(dialog, look, layer);
    }

    /// Like [`Sheet::bare`], but `steps` stand below what it is about, and what it holds lies on a ground of its own.
    pub fn guided(self, steps: El, look: &Look, layer: &mut Vec<El>) {
        self.stepwise(steps, None, look, layer);
    }

    /// The same, and a sign at its corner closes it.
    pub fn guided_closable(self, steps: El, look: &Look, layer: &mut Vec<El>) {
        let close = self.sign(look);
        self.stepwise(steps, Some(close), look, layer);
    }

    fn stepwise(mut self, steps: El, close: Option<El>, look: &Look, layer: &mut Vec<El>) {
        let theme = &look.theme;
        let (fill, edge) = if theme.dark {
            (Color::WHITE.alpha(0.02), Color::WHITE.alpha(0.05))
        } else {
            (theme.t.background.alpha(0.8), Color::BLACK.alpha(0.05))
        };
        let line = || row().w_full().h(1.0).fill(edge);
        let body = self.body.take().map(|it| {
            let held = col().key("content").w_full().px(24.0).py(20.0).fill(fill).child(it);
            // In a window too low for all of it, this scrolls.
            let part =
                col().key("part").w_full().shrink().min_h(0.0).scroll(ScrollSpec::default()).child(held);
            col().w_full().shrink().min_h(0.0).child(line()).child(part).child(line())
        });
        let buttons = std::mem::take(&mut self.buttons);
        let buttons =
            row().key("buttons").w_full().px(24.0).py(16.0).gap(8.0).justify_end().children(buttons);
        let content = col().w_full().shrink().min_h(0.0).child(self.head(true, look).child(steps));
        let content = content.children(body).child(buttons).children(close);
        over(self.frame(Dialog::new(self.key, self.title)).child(content), look, layer);
    }

    fn head(&self, more: bool, look: &Look) -> El {
        self.head_with(None, more, look)
    }

    fn head_with(&self, sign: Option<El>, more: bool, look: &Look) -> El {
        let t = &look.theme.t;
        let title = text(self.title.to_owned()).key("title").font(font::DIALOG).color(t.foreground);
        let title = title.wrap().wrap_anywhere().role("heading");
        let why = (!self.why.is_empty()).then(|| {
            let why = text(self.why.to_owned()).key("why").font(font::UI).color(t.muted_foreground);
            why.wrap().wrap_anywhere().selectable(true)
        });
        col()
            .key("head")
            .w_full()
            .px(24.0)
            .pt(24.0)
            .pb(if more { 12.0 } else { 24.0 })
            .gap(8.0)
            .child(match sign {
                Some(sign) => {
                    row().key("named").w_full().gap(8.0).center_y().child(sign).child(title.shrink())
                }
                None => title,
            })
            .children(why)
    }

    fn frame(&self, dialog: Dialog) -> Dialog {
        dialog
            .header(false)
            .layer_margin(size::DIALOG_MARGIN)
            .open(true)
            .width(self.width)
            .fit()
            .on_close(self.back)
    }

    fn show(self, dialog: Dialog, look: &Look, layer: &mut Vec<El>) {
        let head = self.head(self.body.is_some(), look);
        self.show_below(head, dialog, look, layer);
    }

    fn show_below(mut self, head: El, dialog: Dialog, look: &Look, layer: &mut Vec<El>) {
        let dialog = self.frame(dialog);
        let body = self.body.take().map(|it| it.key("content").w_full().px(24.0).pt(4.0).pb(24.0));
        let dialog = dialog.child(col().w_full().child(head).children(body));
        over(self.with_band(dialog, look), look, layer);
    }

    /// Its buttons, closer together than a dialog is around everything else.
    fn with_band(&mut self, dialog: Dialog, look: &Look) -> Dialog {
        let t = &look.theme.t;
        let buttons = std::mem::take(&mut self.buttons);
        let buttons = row().key("buttons").w_full().my(-8.0).gap(8.0).justify_end().children(buttons);
        dialog.footer(buttons).footer_fill(t.muted.alpha(t.muted.a * 0.72))
    }
}
