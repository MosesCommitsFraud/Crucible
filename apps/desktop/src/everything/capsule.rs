//! What stands in the place of the sign for updates while everything is updated: how far that is, the one thing there is
//! to do about it, and above it how far each computer is.

use crucible_kit::{Button, Kind, Look, Size, Texts};
use crucible_proto::Time;
use crucible_theme::font;
use rune::{Cursor, El, Key, KeyEvent, Span, TextStyle, Tx, col, el, rich, row, text};
use rune_kit::{Placement, Popover};

use super::run::{Machine, Run, Step};
use crate::app::App;
use crate::updates::Stage;

const HEIGHT: f32 = 32.0;
/// From this much room on it says something. The seconds until the start need more, or stand alone.
const ROOM: f32 = 80.0;
const ROOM_FOR_SECONDS: f32 = 192.0;
/// After this it is said that a computer takes long.
const LONG: Time = 3 * 60_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tone {
    Usual,
    Slow,
    Failed,
}

/// The one thing there is to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    Later,
    Retry,
}

impl Act {
    fn name(self, texts: &Texts) -> &'static str {
        match self {
            Self::Later => texts.newer_all_later,
            Self::Retry => texts.retry,
        }
    }

    fn run(self, app: &mut App) {
        match self {
            Self::Later => app.postpone_restart(),
            Self::Retry => app.retry_everything(),
        }
    }
}

struct Said {
    tone: Tone,
    words: String,
    /// How long it takes already, if that is long.
    since: Option<String>,
    act: Option<Act>,
}

fn step(app: &App, machine: &Machine) -> Step {
    let other = machine.home.as_deref().and_then(|it| app.others.get(it));
    machine.step(other.and_then(|it| it.renewal.as_ref()))
}

fn step_name(step: Step, texts: &Texts) -> &'static str {
    match step {
        Step::Programs => texts.newer_all_agents,
        Step::Waits => texts.newer_all_waiting,
        Step::Loading => texts.newer_all_copying,
        Step::Restarting => texts.newer_all_back,
        Step::Done => texts.newer_all_done,
        Step::Failed => texts.newer_all_failed,
    }
}

fn elapsed(since: Time, texts: &Texts) -> String {
    let minutes = since / 60_000;
    let (hour, minute) = (texts.hours_short, texts.minutes_short);
    match minutes {
        0 => format!("<1{minute}"),
        1..60 => format!("{minutes}{minute}"),
        _ => format!("{}{hour} {}{minute}", minutes / 60, minutes % 60),
    }
}

/// The seconds until this app starts anew.
fn left(run: &Run, now: Time) -> Option<Time> {
    run.restart.filter(|_| !run.leaving).map(|it| it.saturating_sub(now).div_ceil(1000))
}

fn said(app: &App, run: &Run, now: Time, texts: &Texts) -> Said {
    let usual = |words: String, act| Said { tone: Tone::Usual, words, since: None, act };
    if run.leaving {
        return usual(texts.newer_all_restarting.to_owned(), None);
    }
    if let Some(left) = left(run, now) {
        return usual(texts.newer_all_restart_in.replacen("{}", &left.to_string(), 1), Some(Act::Later));
    }
    let steps: Vec<(&Machine, Step)> = run.machines.iter().map(|it| (it, step(app, it))).collect();
    let slowest = steps.iter().filter(|it| it.1.goes()).min_by_key(|it| it.0.begun);
    if let Some((slow, _)) = slowest.filter(|it| now.saturating_sub(it.0.begun) >= LONG) {
        let since = Some(elapsed(now - slow.begun, texts));
        return Said { tone: Tone::Slow, words: slow.name.clone(), since, act: None };
    }
    let done = steps.iter().filter(|it| it.1 == Step::Done).count();
    let done = texts.newer_all_done_of.replacen("{done}", &done.to_string(), 1);
    let done = done.replacen("{total}", &steps.len().to_string(), 1);
    if steps.iter().any(|it| it.1.goes()) {
        return usual(done, None);
    }
    if let Stage::Loading(_, percent) = app.updates.stage {
        return usual(texts.newer_all_loading.replacen("{}", &percent.to_string(), 1), None);
    }
    let failed: Vec<&Machine> = steps.iter().filter(|it| it.1 == Step::Failed).map(|it| it.0).collect();
    let words = match failed.as_slice() {
        [] => return usual(done, None),
        [one] => texts.newer_all_failed_one.replacen("{}", &one.name, 1),
        many => (texts.newer_all_many_failed)(many.len()),
    };
    let act = steps.iter().all(|it| it.1.ended()).then_some(Act::Retry);
    Said { tone: Tone::Failed, words, since: None, act }
}

/// `icon` is what the sign shows otherwise, and `room` how wide it may become.
pub fn capsule(app: &App, run: &Run, icon: El, room: f32, look: &Look, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let now = (app.clock)();
    let Said { tone, words, since, act } = said(app, run, now, texts);
    let seconds = left(run, now);
    let is_wide = room >= if seconds.is_some() { ROOM_FOR_SECONDS } else { ROOM };
    let edge = match tone {
        Tone::Usual => None,
        Tone::Slow => Some(t.warning.alpha(0.4)),
        Tone::Failed => Some(t.destructive.alpha(0.4)),
    };
    let ink = if tone == Tone::Failed { t.destructive_foreground } else { t.sidebar_foreground };
    let label = since.iter().fold(words.clone(), |all, it| format!("{all} {it}"));
    let open = app.everything.open;
    let mut trigger = row()
        .key("update")
        .h(HEIGHT)
        .radius(HEIGHT / 2.0)
        .center_y()
        .fill(t.sidebar_control)
        .hover(t.row_hover)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(label)
        .expanded(open)
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .on_press(|app: &mut App| app.everything.open = !app.everything.open);
    if let Some(edge) = edge {
        trigger = trigger.border(1.0, edge);
    }
    let sign = match seconds {
        Some(left) => {
            const SECONDS: TextStyle = TextStyle { line_height: 14.0, ..font::SMALL_MEDIUM };
            let left = text(texts.newer_all_seconds.replacen("{}", &left.to_string(), 1));
            row().size(HEIGHT, HEIGHT).center().child(left.font(SECONDS).color(t.sidebar_foreground))
        }
        None => row().size(HEIGHT, HEIGHT).center().child(icon).a11y_hidden(),
    };
    trigger = if is_wide {
        let words = text(words).key("words").font(font::SMALL).color(ink).truncate().shrink();
        let since = since.map(|it| text(it).key("since").font(font::SMALL).color(t.warning_foreground));
        let said = row().grow(1.0).min_w(0.0).pl(12.0).gap(4.0).child(words).children(since);
        let act = act.map(|act| {
            let name = act.name(texts);
            let below = Span::new(0, name.len()).underline(t.muted_foreground.alpha(0.6));
            let name = rich(name, vec![below]).font(font::SMALL).color(t.sidebar_foreground);
            row()
                .key("act")
                .h_full()
                .center_y()
                .child(name)
                .pl(6.0)
                .pr(12.0)
                .cursor(Cursor::Pointer)
                .role("button")
                .label(act.name(texts))
                .focusable(true)
                .focus_ring(2.0, 0.0, look.focus)
                .on_press(move |app: &mut App| act.run(app))
        });
        let sign = act.is_none().then_some(sign);
        trigger.w(room).child(said).children(act).children(sign)
    } else {
        trigger.w(HEIGHT).child(sign)
    };
    let mut popover = Popover::new("everything")
        .trigger(trigger)
        .label(texts.newer_there)
        .open(open)
        .placement(Placement::TopEnd)
        .boundary(crate::view::BELOW_BAR)
        .padding(12.0)
        .width(288.0)
        .on_key(|app: &mut App, key: &KeyEvent, _: &mut Tx| {
            key.key == Key::Escape && std::mem::take(&mut app.everything.open)
        })
        .on_close(|app: &mut App| app.everything.open = false);
    if open {
        popover = popover.child(parts(app, run, act, now, look));
    }
    popover.build(&look.theme.kit, layer)
}

/// How far this app and each computer is.
fn parts(app: &App, run: &Run, act: Option<Act>, now: Time, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let small = |it: String| text(it).font(font::SMALL);
    let line = |key: String, name: &str, state: El| {
        let name = small(name.to_owned()).key("name").color(t.foreground).truncate().shrink();
        row().key(key).w_full().gap(12.0).center_y().child(name).child(el().grow(1.0)).child(state)
    };
    let quiet = |it: String| small(it).key("state").color(t.muted_foreground);
    let own = if run.version.is_some() {
        Some(quiet(own_state(app, run, now, texts)))
    } else if matches!(app.updates.stage, Stage::Loaded(..)) {
        let restart = Button::new(texts.newer_all_restart).kind(Kind::Outline).size(Size::Xs);
        let restart = restart.build(look, |app: &mut App| {
            (app.everything.open, app.updates.asked) = (false, true);
        });
        Some(restart.key("restart"))
    } else {
        None
    };
    let own = own.map(|it| line("app".into(), texts.this_app, it));
    let machines = run.machines.iter().map(|it| {
        let step = step(app, it);
        let mut state = step_name(step, texts).to_owned();
        if step.goes() {
            state.push(' ');
            state.push_str(&elapsed(now.saturating_sub(it.begun), texts));
        }
        let ink = if step == Step::Failed { t.destructive_foreground } else { t.muted_foreground };
        let state = small(state).key("state").color(ink);
        let key = format!("of-{}", it.home.as_deref().unwrap_or("here"));
        let failures = it.failures().enumerate().map(|(at, why)| {
            small(why).key(format!("why-{at}")).color(t.muted_foreground).wrap().wrap_anywhere()
        });
        col().key(key).w_full().child(line("line".into(), &it.name, state)).children(failures)
    });
    let failed = run.machines.iter().any(|it| it.failures().next().is_some());
    let act = act.map(|act| {
        let button = Button::new(act.name(texts)).kind(Kind::Outline).size(Size::Xs);
        let button = button.build(look, move |app: &mut App| act.run(app)).key("act");
        let dismiss = (failed && act == Act::Retry).then(|| {
            let button = Button::new(texts.newer_all_dismiss).kind(Kind::Ghost).size(Size::Xs);
            button.build(look, App::dismiss_everything).key("dismiss")
        });
        row().key("acts").w_full().pt(4.0).gap(4.0).justify_end().child(button).children(dismiss)
    });
    col().key("parts").w_full().gap(4.0).children(own).children(machines).children(act)
}

fn own_state(app: &App, run: &Run, now: Time, texts: &Texts) -> String {
    if run.leaving {
        return texts.newer_all_back.to_owned();
    }
    if let Some(left) = left(run, now) {
        return texts.newer_all_restarts_in.replacen("{}", &left.to_string(), 1);
    }
    match app.updates.stage {
        Stage::Loading(_, percent) => texts.newer_all_loads.replacen("{}", &percent.to_string(), 1),
        _ => texts.newer_all_waits.to_owned(),
    }
}
