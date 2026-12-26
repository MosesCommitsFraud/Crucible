//! The button of a dictation and the pill of its own that says where it stands.

use crucible_kit::{KeepsFocus, Look, spinner, working};
use crucible_theme::{icons, size};
use crucible_voice::microphone::Trouble;
use rune::{Color, Cursor, El, LineCap, Shape, Tx, canvas_with, el, icon, row};

use super::{Failure, Hitch, Stage};
use crate::app::App;
use crate::banner::{Note, Rank, act, close, plain, warning};
use crate::composer::{ROUND, control};
use crate::shortcuts::Shortcut;
use crate::storage::bytes;

/// How many bars the line of the loudness has, and how far each is from the next.
pub const BARS: usize = 49;
const APART: f32 = 4.0;
const THICK: f32 = 2.0;
const HIGH: f32 = 22.0;
/// The room below it on a page without a field. The top belongs to what the page can do.
const BELOW: f32 = 28.0;
/// How high the microphone is on the ground it shares with the button to send.
const SIDE: f32 = size::SEND - 4.0;
/// The share of the line at each end where it fades.
const FADES: f32 = 0.15;

/// The microphone. While something is said it stops that.
pub fn button(app: &App, look: &Look) -> Option<El> {
    if !app.voice.on() {
        return None;
    }
    let (t, texts) = (&look.theme.t, look.texts);
    let stage = &app.voice.stage;
    let sign = match stage {
        // A mark of its own, as the one that stops the agent stands beside it.
        Stage::Recording { .. } => el().size(8.0, 8.0).radius(1.5).fill(t.destructive).key("stop"),
        Stage::Loading { .. } | Stage::Checking | Stage::Starting | Stage::Transcribing => {
            spinner(look, size::ICON, t.muted_foreground)
        }
        _ => icon(&icons::MIC, size::ICON).key("sign").color(t.muted_foreground).a11y_hidden(),
    };
    let says = match stage {
        Stage::Loading { .. } | Stage::Checking => texts.voice_loading,
        Stage::Starting => texts.voice_starting,
        Stage::Recording { .. } => texts.voice_stop,
        Stage::Transcribing => texts.voice_transcribing,
        Stage::Failed(Failure::Text | Failure::Runtime | Failure::Download(_)) => texts.retry,
        Stage::Failed(_) | Stage::Idle | Stage::Nothing(_) => texts.voice_start,
    };
    let keys = app.shortcuts.said(Shortcut::Dictate, texts);
    let mut help = keys.map_or_else(|| says.to_owned(), |keys| format!("{says} ({keys})"));
    if matches!(stage, Stage::Recording { .. }) {
        help = format!("{help}\n{}", texts.voice_escape);
    }
    let waits = app.voice.loads() || *stage == Stage::Transcribing || !app.can_dictate();
    let face = control(look)
        .key("voice")
        .size(size::SEND, SIDE)
        .radius(ROUND - 2.0)
        .center()
        .label(says)
        .help(help)
        .keeps_focus()
        .child(sign);
    Some(if waits {
        face.disabled(true)
    } else {
        face.on_press(|app: &mut App, tx: &mut Tx| app.press_voice(tx))
    })
}

/// How much of the line with the field that takes.
pub fn wide(app: &App) -> f32 {
    if app.voice.on() { size::SEND } else { 0.0 }
}

/// What goes on, while something does, in a pill of its own next to the field.
pub fn pill(app: &App, look: &Look) -> Option<El> {
    if !app.voice.on() {
        return None;
    }
    let inside = match app.voice.stage {
        Stage::Recording { .. } if app.voice.asks_away => note(app, look)?.face(look),
        // The message itself shows it.
        Stage::Starting | Stage::Recording { .. } | Stage::Transcribing if app.waves() => return None,
        Stage::Starting | Stage::Recording { .. } | Stage::Transcribing => heard(app, look),
        _ => note(app, look)?.face(look),
    };
    let whose = app.dictates_for(look.texts);
    Some(match whose {
        // Leads to where it will be written.
        Some(whose) => row()
            .key("whose")
            .min_w(0.0)
            .radius(crate::pill::HIGH / 2.0)
            .hover(look.theme.t.foreground.alpha(0.06))
            .cursor(Cursor::Pointer)
            .role("button")
            .label(whose.clone())
            .help(whose)
            .focusable(true)
            .focus_ring(2.0, 0.0, look.focus)
            .child(inside)
            .on_press(App::go_where_dictated),
        None => inside,
    })
}

/// The same on a page without a field, `wide` at the right of the window, where nothing else would say that somebody
/// listens. It leads back to where the words will be, and its end stops it.
pub fn far_pill(app: &App, look: &Look, wide: f32, (all, high): (f32, f32)) -> Option<El> {
    if app.talks.get() || !app.voice.busy() {
        return None;
    }
    let (t, texts) = (&look.theme.t, look.texts);
    let says = app.dictates_for(texts).unwrap_or_else(|| texts.voice_back.to_owned());
    let back = row()
        .key("whose")
        .min_w(0.0)
        .radius(crate::pill::HIGH / 2.0)
        .hover(t.foreground.alpha(0.06))
        .cursor(Cursor::Pointer)
        .role("button")
        .label(says.clone())
        .help(says)
        .focusable(true)
        .focus_ring(2.0, -2.0, look.focus)
        .child(heard(app, look))
        .on_press(App::go_where_dictated);
    let stops = matches!(app.voice.stage, Stage::Starting | Stage::Recording { .. });
    let stop = stops.then(|| {
        row()
            .key("stop")
            .size(26.0, 26.0)
            .mr(2.0)
            .center()
            .radius(13.0)
            .fill(t.foreground.alpha(0.08))
            .hover(t.foreground.alpha(0.08))
            .cursor(Cursor::Pointer)
            .role("button")
            .label(texts.voice_stop)
            .help(texts.voice_stop)
            .focusable(true)
            .focus_ring(2.0, -1.0, look.focus)
            .child(el().size(8.0, 8.0).radius(1.5).fill(t.destructive))
            .on_press(|app: &mut App, tx: &mut Tx| app.press_voice(tx))
    });
    let pill = crate::pill::surface(look).key("voice-pill").max_w(wide - 32.0);
    let pill = pill.child(row().key("line").min_w(0.0).center_y().child(back).children(stop));
    Some(
        row()
            .key("voice-far")
            .absolute(all - wide, high - crate::pill::HIGH - BELOW)
            .w(wide)
            .justify_center()
            .child(pill),
    )
}

/// How loud it is says all there is to say. Once somebody has spoken, the line stays as it was until the words take
/// its place. After refurnish.
fn heard(app: &App, look: &Look) -> El {
    let (says, speaks) = goes_on(app, look);
    let line = levels(app, look).opacity(if speaks { 1.0 } else { 0.5 });
    let place = row().key("voice").role("status").label(says).h(crate::pill::HIGH).min_w(0.0);
    place.px(5.0).center_y().child(line)
}

/// What that is in words, and whether somebody speaks.
fn goes_on(app: &App, look: &Look) -> (&'static str, bool) {
    let texts = look.texts;
    match app.voice.stage {
        Stage::Starting => (texts.voice_starting, false),
        Stage::Transcribing if app.voice.sends() => (texts.voice_sends, false),
        Stage::Transcribing => (texts.voice_transcribing, false),
        _ => (texts.voice_recording, true),
    }
}

/// The same in the message that is dictated.
pub fn wave(app: &App, look: &Look) -> El {
    let wave = app.voice.wave.draw(look);
    // It still goes down when there is nothing more to say about it.
    if app.voice.busy() { wave.role("status").label(goes_on(app, look).0) } else { wave.a11y_hidden() }
}

/// What else there is to say about it.
fn note(app: &App, look: &Look) -> Option<Note> {
    let texts = look.texts;
    let quiet = look.theme.t.muted_foreground;
    let away = |says| vec![close(look, "cancel", says).on_press(App::leave_voice)];
    let cancel = || vec![act(look, "cancel", texts.cancel).on_press(App::leave_voice)];
    let goes = |said: &str| {
        let note = Note::new("voice", plain(look, &icons::MIC), said);
        Note { sign: working(look, quiet).a11y_hidden(), ..note }
    };
    Some(match &app.voice.stage {
        Stage::Recording { .. } if app.voice.asks_away => {
            let on =
                act(look, "keep", texts.voice_go_on).on_press(|app: &mut App| app.voice.asks_away = false);
            let acts = vec![on, act(look, "cancel", texts.voice_discard).on_press(App::leave_voice)];
            Note::new("voice", plain(look, &icons::MIC), texts.voice_discard_ask).rank(Rank::Warns).acts(acts)
        }
        Stage::Idle | Stage::Starting | Stage::Recording { .. } | Stage::Transcribing => return None,
        Stage::Loading { done, total } => {
            let part = (done * 100).checked_div(*total).unwrap_or(0);
            let part = texts.voice_part.replacen("{part}", &part.to_string(), 1);
            goes(texts.voice_loading).detail(part.replacen("{size}", &bytes(*total, texts), 1)).acts(cancel())
        }
        Stage::Checking => goes(texts.voice_checking).detail(bytes(app.voice.bytes(), texts)).acts(cancel()),
        Stage::Nothing(_) => {
            Note::new("voice", plain(look, &icons::MIC_OFF), texts.voice_nothing).acts(away(texts.close))
        }
        Stage::Failed(failure) => {
            let (says, why, again) = broken(failure, look);
            let again = act(look, "again", again).on_press(|app: &mut App, tx: &mut Tx| app.press_voice(tx));
            let acts = app.can_dictate().then_some(again).into_iter().chain(away(texts.close)).collect();
            let note = Note::new("voice", warning(look), says).rank(Rank::Stops).acts(acts);
            if why.is_empty() { note } else { note.detail(why) }
        }
    })
}

/// What went wrong, what can be done about it and what the button for that says.
fn broken(failure: &Failure, look: &Look) -> (String, String, &'static str) {
    let texts = look.texts;
    match failure {
        Failure::Microphone(trouble) => {
            let (says, why) = match trouble {
                Trouble::None => (texts.voice_no_microphone, texts.voice_no_microphone_why),
                Trouble::Blocked => (texts.voice_blocked, texts.voice_blocked_why),
                Trouble::Gone => (texts.voice_gone, ""),
                Trouble::Failed => (texts.voice_not_started, texts.voice_not_started_why),
            };
            (says.to_owned(), why.to_owned(), texts.voice_again)
        }
        Failure::Runtime => (texts.voice_runtime.to_owned(), texts.voice_runtime_why.to_owned(), texts.retry),
        Failure::Text => (texts.voice_failed.to_owned(), String::new(), texts.retry),
        // What is missing says it all.
        Failure::Download(hitch @ Hitch::Space(_)) => {
            (why(*hitch, look).trim_end_matches('.').to_owned(), String::new(), texts.retry)
        }
        Failure::Download(hitch) => (texts.voice_not_loaded.to_owned(), why(*hitch, look), texts.retry),
    }
}

/// Why a download did not work, and what to do about it.
pub fn why(hitch: Hitch, look: &Look) -> String {
    let texts = look.texts;
    match hitch {
        Hitch::Network => texts.voice_offline.to_owned(),
        Hitch::Space(more) => texts.voice_space.replacen("{}", &bytes(more, texts), 1),
        Hitch::Damaged => texts.voice_damaged.to_owned(),
        Hitch::Busy => texts.voice_busy.to_owned(),
        Hitch::Disk => texts.voice_disk.to_owned(),
    }
}

/// How loud it was in the last seconds, the newest at the right. After `VoiceLevelLine.tsx` of T3 Code.
fn levels(app: &App, look: &Look) -> El {
    let ink: Color = look.theme.t.foreground;
    let quiet = BARS - app.voice.levels.len().min(BARS);
    let levels: Vec<f32> = std::iter::repeat_n(0.0, quiet).chain(app.voice.levels.iter().copied()).collect();
    let wide = (BARS - 1) as f32 * APART + THICK;
    canvas_with(move |[wide, high], _| {
        // Where there is less room, the oldest go.
        let shown = (((wide - THICK) / APART) as usize + 1).min(levels.len());
        let last = (shown.max(2) - 1) as f32;
        levels[levels.len() - shown..].iter().enumerate().fold(Shape::new(), |shape, (at, level)| {
            let edge = 1.0 - (2.0 * at as f32 / last - 1.0).abs();
            let tall = (high - 3.0) * level * (0.33 + 0.67 * edge.max(0.0).sqrt());
            let x = THICK / 2.0 + at as f32 * APART;
            let (top, bottom) = ((high - tall) / 2.0, (high + tall) / 2.0);
            // The round ends stand out a little, and make a dot of silence.
            shape.line(
                [x, top],
                [x, bottom + 0.01],
                THICK,
                LineCap::Round,
                ink.alpha(ink.a * (0.28 + 0.72 * level) * (edge / (2.0 * FADES)).clamp(0.0, 1.0)),
            )
        })
    })
    .key("levels")
    .w(wide)
    .h(HIGH)
    .shrink()
    .min_w(0.0)
    .a11y_hidden()
}
