//! Where messages are written, with the model they go to.

use crucible_kit::{Button, Kind, Look, Size, Texts};
use crucible_proto::{Delivery, RequestKind};
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, Icon, Key, KeyEvent, Shadow, Tx, col, el, icon, row, spacer};
use rune_kit::{TextArea, TextAreaMetrics};

use crate::app::App;
use crate::attach::{attached, blind};
use crate::banner::above;
use crate::modes::modes;
use crate::picker::picker;
use crate::{mention, slash, strip};

/// How many lines the field shows before it scrolls.
const LINES: (usize, usize) = (2, 9);

/// A box for what is written and which model gets it. A new thread says below it where it will work.
/// `asks` is what the agent wants to know.
/// `width` is that of the chat. Sending always has its place, what can also be looked up gives way.
pub fn composer(app: &App, look: &Look, width: f32, asks: Option<El>, layer: &mut Vec<El>) -> El {
    let theme = &look.theme;
    let t = &theme.t;
    let actions = row()
        .key("actions")
        .w_full()
        .h(size::SEND)
        .gap(8.0)
        .center_y()
        .child(
            Button::sign(&icons::PAPERCLIP, look.texts.attach)
                .kind(Kind::GhostMuted)
                .size(Size::Sm)
                .help(look.texts.attach)
                .build(look, |app: &mut App, tx: &mut Tx| app.pick_files(tx))
                .key("attach"),
        )
        .child(spacer())
        .child(
            row()
                .key("setup")
                .min_w(0.0)
                .shrink()
                .gap(2.0)
                .center_y()
                .children(picker(app, look, width >= size::CHAT_TIGHTER, layer))
                .children(app.open.map(|_| modes(app, look, width >= size::CHAT_TIGHTER, layer))),
        )
        .child(controls(app, look));
    let field = col()
        .key("write")
        .w_full()
        .children(attached(app, look))
        .children(blind(app, look))
        .child(row().key("line").w_full().px(13.0).pt(13.0).pb(4.0).child(input(app, look)))
        .child(row().key("foot").w_full().px(9.0).pb(9.0).child(actions));
    // On a light ground a shadow lifts it, on a dark one the light on its upper edge.
    let relief = if theme.dark {
        Shadow { y: 1.0, color: Color::WHITE.alpha(0.03), inset: true, ..Shadow::default() }
    } else {
        Shadow { y: 1.0, blur: 2.0, color: Color::BLACK.alpha(0.05), ..Shadow::default() }
    };
    let field = col()
        .key("box")
        .w_full()
        .radius(size::MESSAGE_RADIUS)
        .fill(t.background.mix(t.card, 0.8))
        .border(1.0, if app.dropping { t.primary } else { t.composer_edge })
        .box_shadow(relief)
        .children(slash::list(app, look))
        .children(mention::list(app, look))
        .child(field);
    let place = app.open.is_none().then(|| strip::strip(app, look, width, layer));
    col().key("composer").w_full().child(above(app, look, asks, field)).children(place)
}

fn input(app: &App, look: &Look) -> El {
    let texts = look.texts;
    let mut kit = look.theme.kit.clone();
    kit.metrics.text_area = Some(TextAreaMetrics { style: font::CHAT, padding: 4.0 });
    kit.c.text_faint = look.theme.t.muted_foreground;
    let input = TextArea::new(app.draft())
        .plain()
        .label(texts.message)
        .placeholder(hint(app, texts))
        .auto_grow(LINES.0, LINES.1)
        .width(None)
        .on_edit(App::draft_mut)
        .on_submit(|app: &mut App, _| app.send())
        .on_input_paste(|app: &mut App, content, _| app.paste(content))
        .build(&kit)
        .key("input")
        .on_key_preview(move |app: &mut App, key: &KeyEvent, tx: &mut Tx| {
            let takes = key.key == Key::Tab && !key.mods.shift && app.take_next_step(texts);
            // The field would take the keys that decide a permission for its own, so they are asked first.
            let decides = app.decides().is_some() && app.shortcut_key(key, tx);
            decides
                || takes
                || app.slash_key(key, texts, tx)
                || app.mention_key(key, tx)
                || app.choose_by_key(key)
                || app.recall_key(key)
                || app.other_way_key(key)
        });
    row().key("text").grow(1.0).min_w(0.0).child(input)
}

fn hint(app: &App, texts: &Texts) -> &'static str {
    match app.asked().map(|it| &it.kind) {
        Some(RequestKind::Question { .. }) => texts.own_answer,
        Some(_) => texts.instead,
        None => match app.next_step(texts) {
            Some(step) => step,
            None if app.can_mention() => texts.message_hint,
            None => texts.message_hint_free,
        },
    }
}

/// Stops the agent or sends what is written, whichever there is to do.
fn controls(app: &App, look: &Look) -> El {
    let texts = look.texts;
    let working = app.open.is_some() && app.chat.working();
    let place = row().key("controls").center_y();
    if working && !app.can_send() {
        let square = el().key("sign").size(8.0, 8.0).radius(1.5).fill(Color::WHITE);
        let red = look.theme.t.destructive.alpha(0.9);
        let stop = round(texts.stop, Some(red), square).key("stop").on_press(|app: &mut App| app.stop());
        return place.child(stop);
    }
    let asleep = app.elsewhere().and_then(App::wakeable).is_some();
    let (says, glyph): (_, &'static Icon) = if asleep {
        (texts.wake_and_send, &icons::ARROW_UP)
    } else if !working || app.asked().is_some() {
        (texts.send, &icons::ARROW_UP)
    } else if app.delivery(false) == Delivery::Steer {
        (texts.steer, &icons::CORNER_UP_RIGHT)
    } else {
        (texts.queue, &icons::LIST_PLUS)
    };
    let t = &look.theme.t;
    let (ink, fill) =
        if app.can_send() { (t.primary_foreground, Some(t.primary)) } else { (t.muted_foreground, None) };
    let sign = icon(glyph, size::ICON).key("sign").color(ink).a11y_hidden();
    let face = round(says, fill, sign).key("send");
    place.child(if app.can_send() {
        face.on_press(|app: &mut App| app.send())
    } else {
        face.fill(t.foreground.alpha(0.12))
    })
}

/// The one round button. Without a `fill` it cannot be pressed.
fn round(label: &str, fill: Option<Color>, sign: El) -> El {
    let face = row()
        .size(size::SEND, size::SEND)
        .center()
        .radius(size::SEND / 2.0)
        .role("button")
        .label(label)
        .help(label)
        .child(sign);
    let Some(fill) = fill else { return face.disabled(true).cursor(Cursor::Default) };
    let light = Shadow { y: 1.0, color: Color::WHITE.alpha(0.16), inset: true, ..Shadow::default() };
    let below = Shadow { y: 1.0, blur: 2.0, color: fill.alpha(0.24), ..Shadow::default() };
    face.fill(fill)
        .hover(Color::WHITE.alpha(0.10))
        .press_scale(0.96)
        .box_shadow(light)
        .box_shadow(below)
        .focusable(true)
        .cursor(Cursor::Pointer)
}

/// How a button beside the model looks: quiet until the pointer is on it.
pub fn control(look: &Look) -> El {
    row()
        .h(size::STEP)
        .px(9.0)
        .gap(6.0)
        .min_w(0.0)
        .shrink()
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover(look.theme.t.accent)
        .cursor(Cursor::Pointer)
        .role("button")
        .focusable(true)
}

impl App {
    /// A number answers a question, unless something is being written.
    fn choose_by_key(&mut self, key: &KeyEvent) -> bool {
        let Key::Text(text) = &key.key else { return false };
        let Some(number) = ('1'..='9').position(|it| text.as_str().eq(it.encode_utf8(&mut [0; 4]))) else {
            return false;
        };
        let Some(request) = self.asked().filter(|_| !self.written()).cloned() else { return false };
        self.chat.choose_number(&request, number)
    }

    /// Enter with the control key sends the other way than Enter alone: it waits instead of reaching the agent at
    /// once. In an empty field it is about the first message that waits.
    fn other_way_key(&mut self, key: &KeyEvent) -> bool {
        if key.key != Key::Enter || !(key.mods.ctrl || key.mods.cmd) || self.asked().is_some() {
            return false;
        }
        if self.can_send() {
            self.send_as(self.delivery(true));
        } else if let Some(first) = self.first_waiting() {
            self.send_now(first);
        }
        true
    }
}
