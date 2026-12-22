//! The messages that wait for the running turn, where they will end up.

use crucible_kit::{Button, Kind, Look, Size, keycaps};
use crucible_proto::{Queued, Thread, TurnId};
use crucible_theme::{font, icons, size};
use rune::{El, col, icon, row, text};

use crate::app::App;
use crate::approval::cards;
use crate::attach::shown;
use crate::background;

/// So many are shown before the rest folds away.
const SHOWN: usize = 3;

impl App {
    /// The first message that waits, if it can go to the agent while that works.
    pub fn first_waiting(&self) -> Option<TurnId> {
        self.thread().filter(|_| self.steers())?.queue.first().map(|it| it.turn)
    }
}

/// What the agent waits for, what waits for the agent, and what goes on beside them.
pub fn queue(app: &App, look: &Look) -> Vec<El> {
    let t = &look.theme.t;
    let waits = app.question().map(|_| {
        let words = text(look.texts.awaits_answer).font(font::CHAT).color(t.muted_foreground);
        let sign = icon(&icons::MESSAGE_CIRCLE, size::ICON).color(t.muted_foreground).a11y_hidden();
        row().key("waits").w_full().h(size::STEP).px(6.0).gap(10.0).center_y().child(sign).child(words)
    });
    let list = app.thread().and_then(|it| waiting(app, it, app.first_waiting(), app.steers(), look));
    waits
        .into_iter()
        .chain(app.open.into_iter().flat_map(|it| cards(app, look, it)))
        .chain(list)
        .chain(background::lines(app, look))
        .collect()
}

/// The messages that wait in a thread, of which the keys send the `first` one at once.
pub fn waiting(app: &App, thread: &Thread, first: Option<TurnId>, steers: bool, look: &Look) -> Option<El> {
    let waiting = &thread.queue;
    let folds = waiting.len() > SHOWN;
    let shown = if folds && !app.all_waiting { SHOWN } else { waiting.len() };
    let messages = waiting[..shown].iter().map(|it| queued(app, it, first == Some(it.turn), steers, look));
    (!waiting.is_empty()).then(|| {
        let more = folds.then(|| {
            let (said, glyph) = if app.all_waiting {
                (look.texts.show_fewer.to_owned(), &icons::CHEVRON_UP)
            } else {
                ((look.texts.show_all_queued)(waiting.len()), &icons::CHEVRON_DOWN)
            };
            Button::new(&said)
                .kind(Kind::GhostMuted)
                .size(Size::Xs)
                .after(glyph)
                .build(look, |app: &mut App| app.all_waiting = !app.all_waiting)
                .key("more")
                .expanded(app.all_waiting)
        });
        col().key("queue").w_full().pt(16.0).gap(12.0).items_end().children(messages).children(more)
    })
}

/// Dashed and without a ground: it has not been sent yet.
fn queued(app: &App, waiting: &Queued, first: bool, steers: bool, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let turn = waiting.turn;
    let files = (!waiting.attachments.is_empty()).then(|| {
        let files = waiting.attachments.iter();
        let files = files.map(|it| shown(app, look, it, size::ROW).key(it.path.clone()));
        row().key("attached").gap(4.0).flex_wrap().children(files)
    });
    let said = (!waiting.text.is_empty()).then(|| {
        text(waiting.text.clone())
            .key("said")
            .font(font::UI)
            .color(t.muted_foreground)
            .wrap()
            .wrap_anywhere()
            .selectable(true)
    });
    let bubble = col()
        .key("bubble")
        .max_w(look.chat * 0.8)
        .shrink()
        .px(13.0)
        .py(9.0)
        .gap(8.0)
        .radius(size::MESSAGE_RADIUS)
        .border(1.0, t.muted_foreground.alpha(0.4))
        .border_dash(3.0, 3.0)
        .children(files)
        .children(said);
    let now = steers.then(|| {
        let caps = [texts.key_ctrl.to_owned(), "↵".to_owned()];
        let keys = first.then(|| keycaps(look, &caps).key("keys").a11y_hidden());
        Button::new(texts.send_now)
            .kind(Kind::GhostMuted)
            .size(Size::Xs)
            .glyph(&icons::ARROW_UP)
            .help(texts.into_the_turn)
            .build(look, move |app: &mut App| app.send_now(turn))
            .key("now")
            .children(keys)
    });
    let sign = |glyph, said, help, key: &str, act: fn(&mut App, TurnId)| {
        Button::sign(glyph, said)
            .kind(Kind::GhostMuted)
            .size(Size::Xs)
            .help(help)
            .build(look, move |app: &mut App| act(app, turn))
            .key(key.to_owned())
    };
    let edit = sign(&icons::PENCIL, texts.edit_queued, texts.edit_in_the_field, "edit", |app, it| {
        app.edit_queued(it)
    });
    let remove =
        sign(&icons::X, texts.remove_queued, texts.remove_from_queue, "remove", |app, it| app.unqueue(it));
    let actions = row().key("actions").gap(2.0).pr(4.0).center_y().children(now).child(edit).child(remove);
    col()
        .key(turn.to_string())
        .w_full()
        .gap(4.0)
        .items_end()
        .role("group")
        .label(texts.queued)
        .child(bubble)
        .child(actions)
}
