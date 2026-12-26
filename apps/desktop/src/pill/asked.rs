//! What waits for a decision or an answer: of the open thread, or of one that works for it.

use crucible_kit::{Dots, KeepsFocus, Look};
use crucible_proto::{Request, RequestKind, ThreadId};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Icon, Tx, col, icon, row, spacer, text};

use super::{HIGH, go};
use crate::app::App;
use crate::banner::act;
use crate::{approval, emblem, plan, question, wishes};

/// A request with its place among those that wait.
pub struct Asked<'a> {
    pub request: &'a Request,
    pub at: usize,
    pub count: usize,
}

impl App {
    /// What waits for a decision: first of the open thread, then of those beneath it. A plan of the thread itself is
    /// read in the conversation.
    pub(super) fn to_answer(&self) -> Option<Asked<'_>> {
        let open = self.open?;
        // What the field answers is always shown.
        let asked = self.asked();
        let own = self.state.requests_of(open).filter(|it| !matches!(it.kind, RequestKind::Plan { .. }));
        let own: Vec<_> = own.collect();
        if !own.is_empty() && asked.is_none_or(|it| it.thread == open) {
            let at = own.iter().position(|it| Some(it.id) == asked.map(|it| it.id)).unwrap_or(0);
            return Some(Asked { request: own[at], at: 0, count: own.len() });
        }
        let (request, at, count) = self.beneath_shown()?;
        Some(Asked { request, at, count })
    }
}

fn sign(request: &Request) -> &'static Icon {
    match &request.kind {
        RequestKind::Question { .. } => &icons::MESSAGE_CIRCLE_QUESTION_MARK,
        RequestKind::Secret(_) => &icons::KEY_ROUND,
        RequestKind::Plan { .. } => &icons::LIST_TODO,
        RequestKind::Permission { .. } => &icons::SHIELD,
    }
}

fn title<'a>(app: &App, look: &Look, request: &'a Request) -> &'a str {
    let texts = look.texts;
    match &request.kind {
        RequestKind::Question { questions } => {
            let at = app.chat.question_at(request.id).min(questions.len().saturating_sub(1));
            let header = questions.get(at).map_or("", |it| it.header.trim());
            if header.is_empty() { texts.awaits_answer } else { header }
        }
        RequestKind::Secret(_) => texts.awaits_answer,
        RequestKind::Plan { .. } => texts.plan_waits,
        RequestKind::Permission { .. } => approval::title(request, texts),
    }
}

/// What is asked for, in the middle of the pill. A press folds the rest away.
pub fn head(app: &App, look: &Look, asked: &Asked, open: bool) -> El {
    let (t, texts, id) = (&look.theme.t, look.texts, asked.request.id);
    let title = title(app, look, asked.request);
    let from = (app.open != Some(asked.request.thread)).then(|| name(app, asked.request.thread));
    let named = from.map_or(title.to_owned(), |it| format!("{title}, {it}"));
    let quiet = |it: String| text(it).font(font::even(font::SMALL)).color(t.muted_foreground);
    let question = matches!(asked.request.kind, RequestKind::Question { .. });
    let says = match (question, open) {
        (true, true) => texts.hide_question,
        (true, false) => texts.show_question,
        (false, true) => texts.hide_request,
        (false, false) => texts.show_request,
    };
    let glyph = if open { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_UP };
    let sign = match question {
        true => Dots::Asks.still(14.0, t.warning_foreground),
        false => icon(sign(asked.request), 14.0).color(t.warning_foreground).a11y_hidden(),
    };
    let sign = sign.key("sign");
    // While it is open, what steps through them says it.
    let count = (asked.count > 1 && (!open || from.is_none()))
        .then(|| quiet(format!("{}/{}", asked.at + 1, asked.count)).key("count"));
    row()
        .key("head")
        .grow(1.0)
        .min_w(0.0)
        .h(HIGH)
        .px(13.0)
        .gap(8.0)
        .center_y()
        .justify_center()
        .radius(HIGH / 2.0)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{named}. {says}"))
        .expanded(open)
        .focusable(true)
        .focus_ring(2.0, -2.0, look.focus)
        .keeps_focus()
        .child(sign)
        .child(
            text(title.to_owned())
                .key("title")
                .font(font::SMALL_MEDIUM)
                .color(t.foreground)
                .truncate()
                .shrink(),
        )
        .children(
            from.filter(|_| !open)
                .map(|it| quiet(it.to_owned()).key("from").max_w(180.0).truncate().shrink()),
        )
        .children(count)
        .child(icon(glyph, 12.0).key("fold").color(t.muted_foreground).a11y_hidden())
        .on_press(move |app: &mut App| app.keep_writing(|app| app.chat.fold_question(id)))
}

fn name(app: &App, thread: ThreadId) -> &str {
    app.state.threads.get(&thread).map_or("", |it| it.title.as_str())
}

/// Who asks, the way to the others that do, and the one to where it is asked.
fn asker(app: &App, look: &Look, request: &Request, steps: Option<(usize, usize)>) -> El {
    let (t, texts, thread) = (&look.theme.t, look.texts, request.thread);
    let name = name(app, thread);
    let account = app.state.threads.get(&thread).and_then(|it| app.account_of(it));
    let face = match account {
        Some(it) => emblem::agent(&it.provider, look, 14.0),
        None => icon(&icons::AGENT, 14.0).color(t.muted_foreground).a11y_hidden(),
    };
    let says = if request.kind.wants_input() { texts.open_question } else { texts.open_approval };
    let steps = steps.filter(|it| it.1 > 1).map(|it| {
        stepper(look, it, true, [texts.previous_asker, texts.next_asker], |app: &mut App, on| {
            app.step_beneath(on)
        })
    });
    let who = text(name.to_owned()).key("name").font(font::SMALL_MEDIUM).color(t.foreground.alpha(0.95));
    row()
        .key("asker")
        .w_full()
        .min_h(26.0)
        .gap(7.0)
        .center_y()
        .child(face.key("who"))
        .child(who.truncate().shrink().help_when_truncated(name.to_owned()))
        .child(spacer())
        .children(steps)
        .child(act(look, "open", says).on_press(move |app: &mut App, tx: &mut Tx| go(app, thread, tx)))
}

/// One line about the first of those beneath the thread that wait too.
pub fn waits_below(app: &App, look: &Look) -> Option<El> {
    let (request, _, _) = app.beneath_shown()?;
    Some(asker(app, look, request, None))
}

pub fn inside(app: &App, look: &Look, asked: &Asked, high: f32, above: &mut Vec<El>) -> El {
    let request = asked.request;
    let from = (app.open != Some(request.thread)).then(|| {
        let asker = asker(app, look, request, Some((asked.at, asked.count)));
        row().key("from").w_full().pl(14.0).pr(8.0).pt(6.0).child(asker)
    });
    let body = match &request.kind {
        RequestKind::Question { .. } => question::panel(app, look, high).unwrap_or_else(col),
        RequestKind::Plan { plan: said } => {
            approval::menus(app, look, request.thread, above);
            col().w_full().padding(6.0).child(plan::card(app, look, request.id, said))
        }
        RequestKind::Secret(_) => {
            wishes::menus(app, look, request, above);
            wishes::card(app, look, request)
        }
        RequestKind::Permission { .. } => approval::body(app, look, request, above),
    };
    col().w_full().children(from).child(body)
}

/// Which one of how many is shown, between the ways to the one before and the one after. `round` goes on with the first
/// after the last.
pub fn stepper(
    look: &Look,
    (at, count): (usize, usize),
    round: bool,
    [before, after]: [&'static str; 2],
    step: impl Fn(&mut App, bool) + Clone + 'static,
) -> El {
    let t = &look.theme.t;
    let way = |key: &'static str, says: &'static str, glyph: &'static Icon, on: bool| {
        let can = round || if on { at + 1 < count } else { at > 0 };
        let step = step.clone();
        let ink = t.muted_foreground.alpha(t.muted_foreground.a * if can { 1.0 } else { 0.4 });
        let face = row()
            .key(key)
            .size(size::TARGET, size::TARGET)
            .center()
            .radius(size::TARGET / 2.0)
            .role("button")
            .label(says);
        let face = face.child(icon(glyph, 12.0).color(ink).a11y_hidden());
        if !can {
            return face.disabled(true).cursor(Cursor::Default);
        }
        face.help(says)
            .hover(t.foreground.alpha(0.08))
            .cursor(Cursor::Pointer)
            .focusable(true)
            .focus_ring(2.0, 0.0, look.focus)
            .keeps_focus()
            .on_press(move |app: &mut App| step(app, on))
    };
    let said = text(format!("{}/{count}", at + 1))
        .key("step")
        .font(font::even(font::TINY))
        .color(t.muted_foreground);
    row()
        .key("steps")
        .center_y()
        .h(size::TARGET)
        .child(way("step-back", before, &icons::CHEVRON_LEFT, false))
        .child(said)
        .child(way("step-on", after, &icons::CHEVRON_RIGHT, true))
}
