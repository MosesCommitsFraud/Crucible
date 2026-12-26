//! The pill above the field: the one thing to know or to decide now, and all else that goes on once it is open.

use crucible_kit::{KeepsFocus, Look};
use crucible_proto::{RequestKind, ThreadId};
use crucible_theme::{icons, size};
use rune::{Align, Cursor, Curve, Easing, El, ScrollSpec, Side, Transition, Tx, col, icon, row};

use crate::app::App;
use crate::banner::{Note, Rank, notes};
use crate::{background, stash, voice};

mod activity;
mod asked;
mod end;
mod moves;
mod room;

use activity::Done;
pub use activity::{leading, pressed};
use asked::Asked;
pub use asked::stepper;
pub use moves::Moves;
pub use room::Room;

/// How high it is while closed, and how far above the field.
pub const HIGH: f32 = 32.0;
const GAP: f32 = 8.0;
const ROOM: f32 = HIGH + GAP;
/// It stays so far inside the window.
const INSIDE: f32 = 8.0;
/// Between two of them.
const APART: f32 = 6.0;
/// How wide it is while open: for what wants an answer, for a command, and for a few short lines.
const WIDE: f32 = 460.0;
const MIDDLE: f32 = 352.0;
const NARROW: f32 = 308.0;
/// The highest it gets, as a share of the window.
const SHARE: f32 = 0.5;

/// How the pill changes its size and place, and all in it with it.
pub const GROWS: Curve = Curve::tween(0.25, Easing::cubic(0.2, 0.8, 0.2, 1.0));
const COMES: Curve = Curve::tween(0.15, Easing::EASE_OUT);
const GOES: Curve = Curve::tween(0.14, Easing::EASE_OUT);
const SHOWS: Curve = Curve::tween(0.18, Easing::EASE_OUT);

/// What there is of the open thread, besides messages.
struct Shown<'a> {
    request: Option<Asked<'a>>,
    face: Option<Note>,
    rest: Vec<El>,
}

impl App {
    pub fn toggle_pill(&mut self) {
        self.pill_open = !self.pill_open;
    }
}

fn shown<'a>(app: &'a App, look: &Look) -> Shown<'a> {
    let request = app.to_answer();
    if let Some(it) = &request {
        // What went wrong is not hidden by what is asked.
        let wrong = [crate::trouble::note(app, look), crate::agents::note::note(app, look)];
        let wrong = wrong.into_iter().flatten().map(|it| it.line(look));
        // Who else waits, while the thread itself does.
        let others = (Some(it.request.thread) == app.open).then(|| asked::waits_below(app, look)).flatten();
        return Shown { face: None, rest: wrong.chain(others).collect(), request };
    }
    let mut notes = notes(app, look);
    let works = activity::note(app, look);
    // It is on the pill before what only informs, and after all that keeps the thread from going on.
    let place = notes.iter().position(|it| it.rank == Rank::Informs).unwrap_or(notes.len());
    let at_rest = background::note(app, look);
    notes.splice(place..place, works.into_iter().chain(at_rest));
    let mut notes = notes.into_iter();
    let face = notes.next();
    let mut rest = activity::rows(app, look);
    // What goes on beside it stands below the line that counts it, or at the edge where the pill itself does.
    if face.as_ref().is_some_and(|it| it.key == "background") {
        rest.extend(background::rows(app, look, false));
    }
    for note in notes {
        let counts = note.key == "background";
        rest.push(note.line(look));
        if counts {
            rest.extend(background::rows(app, look, true));
        }
    }
    Shown { request, face, rest }
}

/// Pushes it above everything that is there so far, and says how much room the conversation leaves it: as much as it
/// needs while closed, however many lines that are, and all of it for what is asked, as that opens by itself.
pub fn pill(app: &App, look: &Look, field: &str, (wide, high): (f32, f32), layer: &mut Vec<El>) -> f32 {
    let shown = shown(app, look);
    let most = wide - 2.0 * GAP;
    let voice = voice::pill(app, look).map(|it| surface(look).key("voice-pill").max_w(most).child(it));
    let stash = stash::badge(app, look);
    let main = shown.request.is_some() || shown.face.is_some();
    let far = app.open.is_some() && app.chat.is_far();
    if !main {
        app.closed_high.set(0.0);
    }
    if !main && !far && stash.is_none() && voice.is_none() {
        return 0.0;
    }
    // That there is more below covers a little of what is read, so that nothing moves for it.
    let least = match voice {
        Some(_) if main => ROOM + APART + HIGH,
        None if !main && stash.is_none() => 0.0,
        _ => ROOM,
    };
    // Both come out from behind the field, right where it is.
    if app.offers_anything() || app.stash_open() {
        return least.min(ROOM);
    }
    let mut above = Vec::new();
    let asks = shown.request.as_ref().is_some_and(|it| !app.chat.is_question_folded(it.request.id));
    // Opened by the user it lies above the conversation, which stays where it is.
    let opened = shown.request.is_none() && app.pill_open && !shown.rest.is_empty();
    let body = |key: String, it: El| {
        let it = col()
            .key(key)
            .w_full()
            .transition(Transition::opacity())
            .transition_motion(SHOWS, GOES)
            .child(it);
        let body = col().key("body").w_full().min_h(0.0).max_h(high * SHARE).shrink().frame_motion(GROWS);
        body.scroll(ScrollSpec::default()).child(it)
    };
    let pill = if let Some(asked) = shown.request {
        let id = asked.request.id;
        let inside = asks.then(|| body(id.to_string(), asked::inside(app, look, &asked, high, &mut above)));
        let besides = (!shown.rest.is_empty())
            .then(|| col().key("besides").w_full().px(10.0).py(4.0).children(shown.rest).frame_motion(GROWS));
        let ruled = (asks || besides.is_some()).then(|| rule(look));
        let narrow = besides.is_none() && crate::question::is_narrow(app);
        let pill = surface(look).children(inside).children(besides);
        let head = foot(app, look, asked::head(app, look, &asked, asks), stash.filter(|_| voice.is_none()));
        if ruled.is_some() {
            let width = if narrow { NARROW } else { WIDE };
            Some(pill.w(width.min(most)).children(ruled).child(head.w_full()))
        } else {
            Some(pill.max_w(most).child(head))
        }
    } else if let Some(face) = shown.face {
        let any = !shown.rest.is_empty();
        let open = any && app.pill_open;
        let width = width(app, &face);
        let list = open.then(|| {
            body("lines-of".into(), col().key("lines").w_full().px(10.0).py(6.0).children(shown.rest))
        });
        let said = row().key("face").grow(1.0).min_w(0.0).center_y();
        // Below a list it begins where the lines of that do.
        let said =
            if open { said.child(face.foot(look)) } else { said.justify_center().child(face.face(look)) };
        let said = said.children(any.then(|| fold(look, open)));
        let foot = foot(app, look, said, stash.filter(|_| voice.is_none()));
        let pill = surface(look).children(list).children(open.then(|| rule(look)));
        Some(if open {
            // A press anywhere else closes it, and still does what it is for.
            pill.w(width.min(most)).child(foot.w_full()).on_any_press(|app: &mut App, _, at, _| {
                let inside = (0.0..=at.w).contains(&at.x) && (0.0..=at.h).contains(&at.y);
                app.pill_open &= inside;
            })
        } else {
            pill.max_w(most).child(foot)
        })
    } else if let Some(stash) = stash.filter(|_| voice.is_none()) {
        Some(surface(look).max_w(most).child(foot(app, look, row().key("nothing"), Some(stash))))
    } else {
        (far && voice.is_none()).then(|| surface(look).max_w(most).child(end::alone(app, look)))
    };
    // The pill itself is measured: what stands around it can be higher than its lines need.
    let measured = |it: El| {
        it.on_layout_tx(|app: &mut App, [_, _, _, high], tx| {
            if app.closed_high.replace(high) == high {
                tx.live_only();
            }
        })
    };
    let pill = pill.map(|it| if main && !asks && !opened { measured(it) } else { it });
    // What is dictated has the place next to the field, and all else moves up for it.
    let line = |key: &str| row().key(key).max_w(wide).min_h(0.0).items_end().frame_motion(GROWS);
    let stack = col().key("pill-stack").max_w(wide).min_h(0.0).gap(APART).items_center().frame_motion(GROWS);
    let stack = stack.max_h((app.pill_above.get() - INSIDE).max(HIGH));
    let stack = stack.on_layout_tx(|app: &mut App, [_, _, _, high], tx| {
        if app.asked_high.replace(high) == high {
            tx.live_only();
        }
    });
    let stack = stack
        .children(pill.map(|it| line("pill-line").child(it)))
        .children(voice.map(|it| line("voice-line").child(it)));
    // Without a height of its own its place stays the same whatever stands in it. The framework would end all motion
    // of what is anchored as soon as the room below the conversation grows with it.
    let place = col().key("pill-place").w(wide).h(0.0).justify_end().items_center().child(stack);
    let place = place.on_layout_tx(|app: &mut App, [_, above, _, _], tx| {
        if (app.pill_above.replace(above) - above).abs() < 1.0 {
            tx.live_only();
        }
    });
    layer.push(place.anchored(field, Side::Top, Align::Center, GAP).anchored_flip(false));
    layer.extend(above);
    if asks {
        ROOM.max(app.asked_high.get() + GAP)
    } else if main {
        least + (app.closed_high.get() - HIGH).max(0.0)
    } else {
        least
    }
}

/// As wide as what is listed needs it.
fn width(app: &App, face: &Note) -> f32 {
    if !matches!(face.key, "working" | "done" | "background") || background::is_long(app) {
        WIDE
    } else if app.chat.running_command().is_some() || app.thread().is_some_and(|it| !it.background.is_empty())
    {
        MIDDLE
    } else {
        NARROW
    }
}

pub fn surface(look: &Look) -> El {
    let t = &look.theme.t;
    let comes =
        Transition::offset(0.0, 3.0).combined(Transition::scale(0.94)).combined(Transition::opacity());
    col()
        .key("pill")
        .min_h(0.0)
        .min_w(0.0)
        .shrink()
        .radius(HIGH / 2.0)
        // What is in it stands still while it grows around it.
        .clip_rounded(HIGH / 2.0)
        .fill(t.card.alpha(0.86))
        .backdrop_blur(16.0)
        .border(1.0, t.foreground.alpha(0.1))
        .frame_motion(GROWS)
        .transition(comes)
        .transition_motion(COMES, GOES)
}

fn rule(look: &Look) -> El {
    let line = col().key("rule").w_full().h(1.0).fill(look.theme.t.foreground.alpha(0.09));
    row().key("rule-place").w_full().px(10.0).frame_motion(GROWS).child(line)
}

/// The line that is always there: what is said, the drafts put aside and the way to the end.
fn foot(app: &App, look: &Look, said: El, stash: Option<El>) -> El {
    let to_end = app.chat.is_far().then(|| end::arrow(app, look));
    row()
        .key("foot")
        .min_w(0.0)
        .min_h(HIGH)
        .center_y()
        .frame_motion(GROWS)
        .child(said)
        .children(stash)
        .children(to_end)
}

/// Shows all else that goes on, or hides it.
fn fold(look: &Look, open: bool) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let says = if open { texts.hide_activity } else { texts.show_activity };
    let sign = if open { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_UP };
    row()
        .key("fold")
        .size(size::TARGET, size::TARGET)
        .mr(4.0)
        .center()
        .radius(size::TARGET / 2.0)
        .hover(t.foreground.alpha(0.08))
        .cursor(Cursor::Pointer)
        .role("button")
        .label(says)
        .help(says)
        .expanded(open)
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .keeps_focus()
        .child(icon(sign, 12.0).color(t.muted_foreground).a11y_hidden())
        .on_press(App::toggle_pill)
}

/// Whether the thread has a plan that waits. It is read and answered in the conversation.
fn has_plan(app: &App, thread: ThreadId) -> bool {
    app.state.requests_of(thread).any(|it| matches!(it.kind, RequestKind::Plan { .. }))
}

/// Leads to a thread.
fn go(app: &mut App, thread: ThreadId, tx: &mut Tx) {
    app.open_named(Some(thread), tx);
}
