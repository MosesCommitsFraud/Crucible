//! Where messages are written, with the model they go to.

use crucible_files::Dragged;
use crucible_kit::{Button, KeepsFocus, Kind, Link, Look, Place, Size, Texts};
use crucible_proto::{Delivery, RequestKind, TurnState};
use crucible_theme::{font, icons, size};
use rune::{
    Color, Cursor, DragPayload, El, Icon, Key, KeyEvent, Mods, PayloadHover, PointerEvent, Shadow, Tx,
    auto_grow, col, el, icon, row, text,
};

use crate::app::App;
use crate::attach::{attached, blind};
use crate::dragged::takes_threads;
use crate::field::chips;
use crate::shortcuts::Shortcut;
use crate::{compact, field, menus, pasted, pill, reply, stash, strip, voice};

const FIELD: &str = "composer-field";
/// Held while the button to send is pressed, it does what it else does not.
const OTHER_WAY: Mods = if cfg!(target_os = "macos") { Mods::CMD } else { Mods::CTRL };
/// How many lines the field shows before it scrolls.
const LINES: (usize, usize) = (1, 9);
/// The field while one line is enough.
const LOW: f32 = 48.0;
/// Between its edge and what is in it.
const EDGE: f32 = 8.0;
const GAP: f32 = 4.0;
/// Between the ground under what stands beside the button to send, and what is on it.
const INSET: f32 = 2.0;
/// How round what can be pressed in it is.
pub const ROUND: f32 = 10.0;

/// A box for what is written. The line below it says where the work is done, by which model and what that may do, and
/// the pill above it what else there is. `width` is that of the chat, `high` that of the window.
pub fn composer(app: &App, look: &Look, (width, high): (f32, f32), layer: &mut Vec<El>) -> El {
    let asks = app.question().is_some();
    let side = crate::info::side(app);
    let wide = (width - 2.0 * side).min(look.chat);
    // Answers are not dictated, but what goes on can be stopped from there as well.
    let voice = voice::button(app, look).filter(|_| if asks { app.voice.busy() } else { !app.held() });
    let trail = row().key("trail").center_y().children(voice);
    let trail = if asks {
        trail.gap(GAP).child(answers(app, look))
    } else {
        // What stands together shares a ground.
        let ground = look.theme.t.foreground.alpha(0.07);
        let trail = if shares(app) { trail.padding(INSET).radius(ROUND + INSET).fill(ground) } else { trail };
        trail.child(controls(app, look))
    };
    let chips = row().key("chips").w(0.0).grow(1.0).h(size::SEND).scroll_x().scroll_edge_fade(20.0).child(
        row()
            .key("row")
            .h_full()
            .gap(6.0)
            .center_y()
            .children(attached(app, look))
            .children(pasted::chips(app, look, layer)),
    );
    let any = app.attaching() || !app.attached().is_empty() || !app.waiting_keys().is_empty();
    let attach = pasted::attach(app, look, layer);
    let room_beside = wide - trail_width(app, look) - 2.0 * EDGE - size::SEND - 2.0 * GAP - 2.0 * TEXT_SIDE;
    let written = input(app, look, room_beside, layer).opacity(if app.held() { 0.65 } else { 1.0 });
    let line = row().key("line").w_full();
    let field = col().key("write").w_full().children(reply::bar(app, look)).children(blind(app, look));
    // One line has everything beside it. More of them, or something to go along, has the full width.
    let waves = app.waves();
    let inside = if !any && !waves && fits(app, look, room_beside) {
        let line = line.min_h(LOW).px(EDGE).gap(GAP).center_y();
        field.child(line.child(attach).child(written).child(trail))
    } else {
        let foot = row().key("foot").w_full().px(EDGE).pb(EDGE).gap(GAP).center_y();
        let foot = foot.child(attach).children(pasted::secure(app, look)).child(chips).child(trail);
        field.child(line.px(13.0).pt(9.0).pb(4.0).child(written)).child(foot)
    };
    let field = takes_threads(face(look, app.dropping || app.mentioning || app.list.naming)).key(FIELD);
    let field = field.children(waves.then(|| voice::wave(app, look))).child(inside);
    let field = field.children((app.mentioning || app.list.naming).then(|| takes(look)));
    let room = pill::pill(app, look, FIELD, (wide, high), layer);
    let menu = menus::card(app, look, FIELD, wide).or_else(|| stash::card(app, look, FIELD, wide));
    // A menu stands on it, and both look like one.
    let round = size::MESSAGE_RADIUS;
    let above = if menu.is_some() { 0.0 } else { round };
    let field = field.corners([above, above, round, round]);
    layer.extend(menu);
    let place = strip::strip(app, look, wide, layer);
    let tray = col().key("box").w_full().corners([above, above, round, round]);
    let tray = tray.fill(look.theme.t.foreground.alpha(0.05)).child(field).child(place);
    col()
        .key("composer")
        .w_full()
        .accepts_payload(|app: &App, it: &DragPayload| {
            it.is::<Dragged>() && app.question().is_none() || app.takes_carried(it)
        })
        .on_payload_hover(|app: &mut App, hover: &PayloadHover, _| app.mentioning = hover.over())
        .on_payload_drop(|app: &mut App, it: &DragPayload, _: PointerEvent, tx: &mut Tx| {
            app.mentioning = false;
            if let Some(Dragged(path)) = it.downcast_ref() {
                app.add_to_draft(&format!("{} ", chips::file(path)), tx);
                app.save();
            } else {
                app.put_carried(it, tx);
            }
        })
        // The pill lies above everything. Its room is here, so that it covers nothing that is said.
        .child(app.pill_room.kept(app.open, room))
        .child(tray)
}

/// Whether what is written has room in one line with everything beside it.
fn fits(app: &App, look: &Look, room: f32) -> bool {
    let draft = app.draft();
    // A sign stands before the words of each.
    let signs = draft.pills().count() as f32 * 20.0;
    let wide = |it: &str| rune::text::measure(it, &[], look.theme.fonts.prompt, None).0;
    !draft.text.contains('\n') && draft.text.len() < 400 && wide(&draft.text) + signs <= room
}

/// Beside the text in its place.
const TEXT_SIDE: f32 = 4.0;

/// How much of the line is for what stands at its end.
fn trail_width(app: &App, look: &Look) -> f32 {
    let words = |it: &str| rune::text::measure(it, &[], font::UI_MEDIUM, None).0;
    match app.question() {
        Some((_, at, all)) => {
            let before = if at > 0 { size::STEP + 6.0 } else { 0.0 };
            let stop = if app.chat.working() { size::STEP + 6.0 } else { 0.0 };
            let voice = if app.voice.busy() { voice::wide(app) + GAP } else { 0.0 };
            words(next_says(look.texts, at, all.len())) + 24.0 + before + stop + voice
        }
        None => size::SEND + compact::wide(app, look) + voice::wide(app),
    }
}

/// Whether anything stands beside the button to send.
fn shares(app: &App) -> bool {
    !app.held() && (app.voice.on() || app.compactable().is_some())
}

/// How big that button is, so that the line stays as high as it is.
fn side(app: &App) -> f32 {
    if shares(app) { size::SEND - 2.0 * INSET } else { size::SEND }
}

/// The box around what is written.
pub fn face(look: &Look, takes_files: bool) -> El {
    let (theme, t) = (&look.theme, &look.theme.t);
    // On a light ground a shadow lifts it, on a dark one the light on its upper edge.
    let relief = if theme.dark {
        Shadow { y: 1.0, color: Color::WHITE.alpha(0.03), inset: true, ..Shadow::default() }
    } else {
        Shadow { y: 1.0, blur: 2.0, color: Color::BLACK.alpha(0.05), ..Shadow::default() }
    };
    col()
        .w_full()
        .radius(size::MESSAGE_RADIUS)
        .fill(look.theme.composer)
        .border(1.0, if takes_files { t.primary } else { t.composer_edge })
        .box_shadow(relief)
}

/// Lies over the field while something is held above it that it takes.
fn takes(look: &Look) -> El {
    let t = &look.theme.t;
    let said = text(look.texts.drop_to_name).font(font::UI_MEDIUM).color(t.primary);
    row()
        .key("takes")
        .role("status")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .center()
        .radius(size::MESSAGE_RADIUS)
        .fill(look.theme.composer.alpha(1.0))
        .border(1.5, t.primary.alpha(0.7))
        .border_dash(6.0, 4.0)
        .child(said)
}

/// The hint has one line at most.
fn cut(said: &str, look: &Look, room: f32) -> String {
    let wide = |it: &str| rune::text::measure(it, &[], look.theme.fonts.prompt, None).0;
    if wide(said) <= room {
        return said.to_owned();
    }
    let ends = said.match_indices(' ').map(|it| format!("{}…", &said[..it.0]));
    ends.take_while(|it| wide(it) <= room).last().unwrap_or_default()
}

fn input(app: &App, look: &Look, room: f32, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let input = field::field(app, look, layer)
        .label(texts.message)
        .placeholder(cut(hint(app, texts), look, room), look.theme.t.muted_foreground)
        .on_edit(App::draft_mut)
        .on_submit(|app: &mut App, _| app.send())
        .on_pill_press(|app: &mut App, id, _, tx| {
            if let Some(it) = field::chips::file_quote(id) {
                let place = Place { path: it.path, line: Some(it.lines.0) };
                app.follow_link(Link::File(place), tx);
                return true;
            }
            if let Some(quote) = field::chips::quote(id) {
                app.show_answer(quote.item, tx);
                return true;
            }
            if let Some(named) = field::chips::thread(id) {
                app.open_named(Some(named.thread), tx);
                return true;
            }
            let Some(path) = field::chips::path(id).filter(|_| app.open.is_some()) else { return false };
            let place = Place { path: path.to_owned(), line: None };
            app.follow_link(Link::File(place), tx);
            true
        })
        .on_input_paste(|app: &mut App, content, _| app.paste(content));
    let input = col()
        .key("input")
        .w_full()
        .py(4.0)
        .px(TEXT_SIDE - field::EDGE)
        .role("textbox")
        .child(auto_grow(input, LINES.0, LINES.1))
        .on_key_preview(move |app: &mut App, key: &KeyEvent, tx: &mut Tx| {
            let takes = key.key == Key::Tab && !key.mods.shift && app.take_next_step(texts);
            // The same for those that lead from message to message. It would move the caret with them.
            let between = key.mods.alt && matches!(key.key, Key::Up | Key::Down);
            // With this one it would only lose the keyboard.
            let stops = key.key == Key::Escape;
            // The menu with the infos lies above, but leaves the keyboard here.
            (stops && std::mem::take(&mut app.info))
                // The field would take the keys that decide a permission for its own, so they are asked first.
                || (app.decides().is_some() && app.shortcut_key(key, tx))
                || app.held_key(key)
                || takes
                || app.menu_key(key, texts, tx)
                || app.stash_key(key, tx)
                || app.paste_key(key, tx)
                || (between && app.shortcut_key(key, tx))
                || app.choose_by_key(key, true, tx)
                || app.recall_key(key)
                || app.markdown_key(key)
                || app.enter_key(key, tx)
                || app.voice_key(key)
                || (stops && app.shortcut_key(key, tx))
        });
    row().key("text").grow(1.0).min_w(0.0).child(input)
}

fn hint(app: &App, texts: &Texts) -> &'static str {
    match app.asked().map(|it| &it.kind) {
        Some(RequestKind::Question { .. })
            if app.question().is_some_and(|it| it.2[it.1].options.is_empty()) =>
        {
            texts.type_answer
        }
        Some(RequestKind::Question { .. }) => texts.own_answer,
        Some(_) if app.refuses_with_words() => texts.instead_feedback,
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
    if app.held() {
        let sign = crucible_kit::working(look, look.theme.t.muted_foreground);
        return row().key("controls").center_y().child(round(texts.held, size::SEND, None, sign).key("send"));
    }
    let (place, side) = (row().key("controls").center_y(), side(app));
    let can = app.can_send() || app.can_hold() || app.sends_spoken();
    if app.open.is_some_and(|it| app.changing(it).is_some()) {
        let says = (texts.update_queued, &icons::CHECK);
        return place.child(send(look, side, says, can, |app: &mut App| app.send()));
    }
    if app.can_resume() {
        let says = (texts.resume_thread, &icons::PLAYER_PLAY_FILLED);
        return place.child(send(look, side, says, true, |app: &mut App| app.send()));
    }
    if working && !can {
        return place.child(own_stop(app, look, side));
    }
    let asleep = app.elsewhere().and_then(App::wakeable).is_some();
    let compacts = app.compactable().filter(|_| app.compacts_first());
    let compacts = compacts.map(|it| texts.compact_says.replacen("{}", &crate::info::tokens(it, texts), 1));
    let (says, glyph): (_, &'static Icon) = if asleep {
        (texts.wake_and_send, &icons::ARROW_UP)
    } else if !working || app.asked().is_some() {
        (texts.send, &icons::ARROW_UP)
    } else if app.delivery(false) == Delivery::Steer {
        (texts.steer, &icons::CORNER_UP_RIGHT)
    } else {
        (texts.queue, &icons::LIST_PLUS)
    };
    let mut send = send(look, side, (says, glyph), can, |app: &mut App| app.send());
    if let Some(blocked) = app.keys_block(texts) {
        send = send.label(blocked).help(blocked);
    } else if let Some(help) = compacts {
        send = send.label(texts.compact_and_send).help(help);
    } else if let Some(help) = other_way(app, texts).filter(|_| can) {
        send = send.help(help).on_press_with(OTHER_WAY, |app: &mut App| app.send_as(app.delivery(true)));
    }
    match compact::toggle(app, look) {
        Some(first) => place.child(first.h(side)).child(send),
        None => place.child(send),
    }
}

/// Says what a press on the button does while the agent works, and how to do the other thing.
fn other_way(app: &App, texts: &Texts) -> Option<String> {
    let steers = app.delivery(false) == Delivery::Steer;
    if app.asked().is_some() || steers == (app.delivery(true) == Delivery::Steer) {
        return None;
    }
    let mac = cfg!(target_os = "macos");
    let modifier = if mac { "⌘" } else { texts.key_ctrl };
    let keys = app.shortcuts.said(Shortcut::SendOther, texts);
    let help = match (steers, &keys) {
        (true, None) => texts.steer_or_queue,
        (true, Some(_)) => texts.steer_or_queue_by,
        (false, None) => texts.queue_or_steer,
        (false, Some(_)) => texts.queue_or_steer_by,
    };
    let help = help.replacen("{modifier}", modifier, 1);
    Some(keys.map_or_else(|| help.clone(), |keys| help.replacen("{shortcut}", &keys, 1)))
}

pub fn send(
    look: &Look,
    side: f32,
    (says, glyph): (&str, &'static Icon),
    can: bool,
    act: fn(&mut App),
) -> El {
    let t = &look.theme.t;
    let ink = if can { t.primary_foreground } else { t.muted_foreground };
    let sign = icon(glyph, size::ICON).key("sign").color(ink).a11y_hidden();
    let face = round(says, side, can.then_some(t.primary), sign).key("send");
    if can { look.theme.strong(face).on_press(act) } else { face.fill(t.foreground.alpha(0.12)) }
}

fn next_says(texts: &Texts, at: usize, all: usize) -> &'static str {
    if at + 1 < all { texts.next_question } else { texts.submit_answers }
}

/// Leads from one question to the next and sends the answers in the end. Stopping stays possible.
fn answers(app: &App, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let Some((_, at, all)) = app.question() else { return row() };
    let before = (at > 0).then(|| {
        let before = Button::sign(&icons::CHEVRON_LEFT, texts.previous_question);
        let before = before.kind(Kind::Outline).size(Size::Sm);
        before.build(look, App::previous_question).key("before").keeps_focus()
    });
    let says = next_says(texts, at, all.len());
    let next = row()
        .key("send")
        .h(size::STEP)
        .px(12.0)
        .center()
        .radius(ROUND)
        .fill(t.primary)
        .role("button")
        .label(says)
        .keeps_focus()
        .child(text(says).font(font::UI_MEDIUM).color(t.primary_foreground));
    let next = if app.can_send() {
        next.hover(Color::WHITE.alpha(0.10)).focusable(true).cursor(Cursor::Pointer).on_press(App::send)
    } else {
        next.disabled(true).cursor(Cursor::Default).opacity(size::OFF)
    };
    let stop = app.chat.working().then(|| own_stop(app, look, size::STEP));
    row().key("controls").gap(6.0).center_y().children(before).child(next).children(stop)
}

/// The one for the open thread. It was pressed already while the turn comes to its end.
fn own_stop(app: &App, look: &Look, side: f32) -> El {
    let stops = app.chat.last_turn().is_some_and(|it| it.state == TurnState::Stopping);
    let button = stop(look, side, |app: &mut App| app.stop());
    if !stops {
        return button;
    }
    let says = look.texts.stopping;
    button.label(says).help(says).disabled(true).cursor(Cursor::Default).opacity(size::OFF)
}

pub fn stop(look: &Look, side: f32, act: impl Fn(&mut App) + 'static) -> El {
    let square = el().key("sign").size(8.0, 8.0).radius(1.5).fill(Color::WHITE);
    let red = look.theme.t.destructive.alpha(0.9);
    round(look.texts.stop, side, Some(red), square).key("stop").on_press(act)
}

/// The one button of the field. Without a `fill` it cannot be pressed.
fn round(label: &str, side: f32, fill: Option<Color>, sign: El) -> El {
    let face =
        row().size(side, side).center().radius(ROUND).role("button").label(label).help(label).child(sign);
    let Some(fill) = fill else { return face.disabled(true).cursor(Cursor::Default) };
    face.fill(fill).hover(Color::WHITE.alpha(0.10)).press_scale(0.96).focusable(true).cursor(Cursor::Pointer)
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
        .hover(look.theme.calm.rest)
        .cursor(Cursor::Pointer)
        .role("button")
        .focusable(true)
}
