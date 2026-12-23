//! The messages that wait for the running turn, where they will end up.

use crucible_chat::{TALLEST, sender_line, sender_name, sent_by_crucible};
use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::{Queued, Sender, Thread, TurnId, sender_of, with_key_names, without_quotes};
use crucible_theme::{font, icons, size};
use rune::{El, ScrollSpec, Tx, col, icon, row, text};

use crate::app::App;
use crate::approval::cards;
use crate::attach::shown;
use crate::shortcuts::Shortcut;
use crate::{background, beneath, goal, lost};

pub mod change;

/// So many are shown before the rest folds away.
const SHOWN: usize = 3;

/// What the agent waits for, what waits for the agent, and what goes on beside them.
pub fn queue(app: &App, look: &Look) -> Vec<El> {
    let t = &look.theme.t;
    let waits = app.question().map(|_| {
        let words = text(look.texts.awaits_answer).font(font::CHAT).color(t.muted_foreground);
        let sign = icon(&icons::MESSAGE_CIRCLE, size::ICON).color(t.muted_foreground).a11y_hidden();
        row().key("waits").w_full().h(size::STEP).px(6.0).gap(10.0).center_y().child(sign).child(words)
    });
    let below = waits.is_some() || app.open.is_some_and(|it| app.to_decide(it).next().is_some());
    let list = app.thread().and_then(|it| waiting(app, it, app.first_waiting(), app.steers(), look));
    // Each line of the conversation brings its own space below.
    let list = list.map(|it| it.pt(if below { 10.0 } else { 0.0 }).pb(10.0));
    waits
        .into_iter()
        .chain(app.open.into_iter().flat_map(|it| cards(app, look, it)))
        .chain(list)
        .chain(beneath::line(app, look))
        .chain(background::lines(app, look))
        .chain(lost::card(app, look))
        .chain(goal::shown(app, look))
        .collect()
}

/// The messages that wait in a thread, of which the keys send the `first` one at once.
pub fn waiting(app: &App, thread: &Thread, first: Option<TurnId>, steers: bool, look: &Look) -> Option<El> {
    let waiting = &thread.queue;
    let folds = waiting.len() > SHOWN;
    let shown = if folds && !app.all_waiting { SHOWN } else { waiting.len() };
    let messages =
        waiting[..shown].iter().map(|it| queued(app, thread, it, first == Some(it.turn), steers, look));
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
        col().key("queue").w_full().gap(12.0).items_end().children(messages).children(more)
    })
}

/// Dashed and without a ground: it has not been sent yet.
fn queued(app: &App, thread: &Thread, waiting: &Queued, first: bool, steers: bool, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let turn = waiting.turn;
    let changing = app.changing(thread.id) == Some(turn);
    let (ink, edge) = if changing {
        (t.foreground, t.primary.alpha(0.6))
    } else {
        (t.muted_foreground, t.muted_foreground.alpha(0.4))
    };
    let files = (!waiting.attachments.is_empty()).then(|| {
        let files = waiting.attachments.iter();
        let files = files.map(|it| shown(app, look, it, size::ROW).key(it.path.clone()));
        row().key("attached").gap(4.0).flex_wrap().children(files)
    });
    let sender = sender_of(&waiting.text);
    let words = sender.as_ref().map_or(waiting.text.as_str(), |it| it.1);
    let said = (!words.is_empty()).then(|| {
        text(with_key_names(&without_quotes(words)))
            .key("said")
            .font(font::UI)
            .color(ink)
            .wrap()
            .wrap_anywhere()
            .selectable(true)
    });
    let widest = look.chat * 0.8;
    let bubble = col()
        .key("bubble")
        .max_w(widest)
        .shrink()
        .radius(size::MESSAGE_RADIUS)
        .border(1.0, edge)
        .border_dash(3.0, 3.0);
    let from = match &sender {
        Some((Sender::Agent { thread, title }, _)) => Some((*thread, title)),
        _ => None,
    };
    let bubble = if let Some((thread, title)) = from {
        let key = format!("queued-{turn}");
        let open = app.chat.is_open(&key, false);
        let now = app.state.threads.get(&thread).map(|it| it.title.as_str());
        let line = sender_line(look, widest, sender_name(now, title).as_deref(), words, open);
        let line = line.on_press(move |app: &mut App| app.chat.toggle(&key, false));
        let said = said.filter(|_| open).map(|it| {
            col()
                .key("words")
                .w_full()
                .max_h(TALLEST)
                .px(12.0)
                .pb(8.0)
                .scroll(ScrollSpec::default())
                .child(it)
        });
        let bubble = bubble.child(line).children(said);
        if open { bubble.w(widest) } else { bubble }
    } else {
        bubble.px(13.0).py(9.0).gap(8.0).children(files).children(said)
    };
    let leads = from.filter(|it| app.state.threads.contains_key(&it.0)).map(|(thread, _)| {
        let leads = Button::new(texts.open_thread).kind(Kind::GhostMuted).size(Size::Xs);
        let leads = leads.build(look, move |app: &mut App, tx: &mut Tx| app.open_named(Some(thread), tx));
        row().key("open").group_opacity(0.0, 1.0).child(leads)
    });
    let actions = row().key("actions").gap(2.0).pr(4.0).center_y().children(leads);
    let actions = if changing {
        actions.children(leaves(thread, look))
    } else {
        let now = (steers && !waiting.fresh).then(|| now(app, turn, first, look));
        actions.children(moves(thread, turn, look)).children(now).children(changes(app, thread, turn, look))
    };
    col()
        .key(turn.to_string())
        .w_full()
        .gap(4.0)
        .items_end()
        .hover_group()
        .role("group")
        .label(texts.queued)
        .children(matches!(sender, Some((Sender::Crucible, _))).then(|| sent_by_crucible(look)))
        .child(bubble)
        .child(actions)
}

/// While it is in the field, all that is left to do here is to leave it as it was.
fn leaves(thread: &Thread, look: &Look) -> [El; 2] {
    let (texts, thread) = (look.texts, thread.id);
    let says = text(texts.changing_queued).key("changing").px(4.0).font(font::SMALL);
    let leave = Button::new(texts.cancel).said(texts.cancel_queued).kind(Kind::Ghost).size(Size::Xs);
    let leave = leave.build(look, move |app: &mut App, tx: &mut Tx| {
        app.leave_change(thread);
        if app.open == Some(thread) {
            app.write(tx);
        }
    });
    [says.color(look.theme.t.foreground), leave.key("leave")]
}

/// Its place among the others, for whoever has the pointer on it.
fn moves(thread: &Thread, turn: TurnId, look: &Look) -> Option<El> {
    let texts = look.texts;
    let way = |up: bool| {
        let (glyph, says, key) = if up {
            (&icons::CHEVRON_UP, texts.move_up, "up")
        } else {
            (&icons::CHEVRON_DOWN, texts.move_down, "down")
        };
        Button::sign(glyph, says)
            .kind(Kind::GhostMuted)
            .size(Size::Xs)
            .help(says)
            .enabled(change::beside(thread, turn, up).is_some())
            .build(look, move |app: &mut App| app.move_queued(turn, up))
            .key(key)
    };
    let several = thread.queue.len() > 1;
    several.then(|| row().key("moves").group_opacity(0.0, 1.0).child(way(true)).child(way(false)))
}

fn now(app: &App, turn: TurnId, first: bool, look: &Look) -> El {
    let texts = look.texts;
    let keys = app.shortcuts.said(Shortcut::SendQueued, texts).filter(|_| first);
    let help = texts.into_the_turn;
    let help = keys.map_or_else(|| help.to_owned(), |it| format!("{help} ({it})"));
    Button::new(texts.send_now)
        .kind(Kind::GhostMuted)
        .size(Size::Xs)
        .glyph(&icons::ARROW_UP)
        .help(&help)
        .build(look, move |app: &mut App| app.send_now(turn))
        .key("now")
}

fn changes(app: &App, thread: &Thread, turn: TurnId, look: &Look) -> [El; 2] {
    let texts = look.texts;
    let sign = |glyph, says| Button::sign(glyph, says).kind(Kind::GhostMuted).size(Size::Xs);
    let can = app.can_change(thread.id);
    let keys = app.shortcuts.said(Shortcut::EditQueued, texts).filter(|_| app.last_waiting() == Some(turn));
    let help = match keys {
        _ if !can => texts.answer_before_queued.to_owned(),
        Some(keys) => format!("{} ({keys})", texts.edit_in_the_field),
        None => texts.edit_in_the_field.to_owned(),
    };
    let edit = sign(&icons::PENCIL, texts.edit_queued).help(&help).enabled(can);
    let edit = edit.build(look, move |app: &mut App, tx: &mut Tx| app.edit_queued(turn, tx));
    let remove = sign(&icons::X, texts.remove_queued).help(texts.remove_from_queue);
    let remove = remove.build(look, move |app: &mut App| app.unqueue(turn));
    [edit.key("edit"), remove.key("remove")]
}
