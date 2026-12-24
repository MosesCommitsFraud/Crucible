//! The pill above the field: the one thing to know or to decide now, and all else that goes on once it is open.

use crucible_kit::{KeepsFocus, Look, duration, working};
use crucible_proto::{Request, RequestKind, ThreadId};
use crucible_theme::{font, icons, size};
use rune::{Align, Cursor, El, Icon, ScrollSpec, Side, col, icon, row, text};

use crate::app::App;
use crate::banner::{Note, Rank, notes, plain};
use crate::{approval, background, beneath, plan, question, stash, voice, wishes};

/// A step is named once it has taken this long, in milliseconds.
const LASTS: u64 = 1_500;

/// How high it is while closed, and how far above the field.
pub const HIGH: f32 = 32.0;
const GAP: f32 = 8.0;
const ROOM: f32 = HIGH + GAP;
/// Between two of them.
const APART: f32 = 6.0;
/// How wide it is while open: for what wants an answer, and for a few lines.
const WIDE: f32 = 460.0;
const NARROW: f32 = 352.0;
/// The highest it gets, as a share of the window.
const SHARE: f32 = 0.5;

/// What there is of the open thread, besides messages.
struct Shown<'a> {
    request: Option<(ThreadId, &'a Request, (usize, usize))>,
    face: Option<Note>,
    rest: Vec<El>,
}

impl App {
    /// What waits for a decision: first of the open thread, then of those beneath it. A plan of the thread itself is
    /// read in the conversation.
    fn to_answer(&self) -> Option<(ThreadId, &Request, (usize, usize))> {
        let open = self.open?;
        let own = self.state.requests_of(open).filter(|it| !matches!(it.kind, RequestKind::Plan { .. }));
        let own: Vec<_> = own.map(|it| (open, it)).collect();
        // The keys answer this one, so it is shown.
        let asked = self.asked().map(|it| it.id);
        let first = own.iter().position(|it| Some(it.1.id) == asked).unwrap_or(0);
        if let Some((thread, request)) = own.get(first) {
            return Some((*thread, request, (1, own.len())));
        }
        let beneath: Vec<_> = beneath::to_decide(self);
        let (thread, request) = *beneath.first()?;
        Some((thread, request, (1, beneath.len())))
    }

    pub fn toggle_pill(&mut self) {
        self.pill_open = !self.pill_open;
    }
}

fn shown<'a>(app: &'a App, look: &Look) -> Shown<'a> {
    let request = app.to_answer();
    if request.is_some() {
        // What went wrong is not hidden by what is asked.
        let wrong = [crate::trouble::note(app, look), crate::agents::note::note(app, look)];
        let rest = wrong.into_iter().flatten().map(|it| it.line(look)).collect();
        return Shown { request, face: None, rest };
    }
    let mut notes = notes(app, look);
    let works = activity(app, look);
    // It is on the pill before what only informs, and after all that keeps the thread from going on.
    let place = notes.iter().position(|it| it.rank == Rank::Informs).unwrap_or(notes.len());
    let below = beneath::note(app, look).map(|it| it.rank(Rank::Warns));
    let at_rest = background::note(app, look);
    let middle = below.into_iter().chain(works).chain(at_rest);
    notes.splice(place..place, middle);
    let mut notes = notes.into_iter();
    let face = notes.next();
    let mut rest: Vec<El> = notes.map(|it| it.line(look)).collect();
    if app.chat.working() {
        rest.splice(..0, tasks(app, look));
    }
    rest.extend(background::rows(app, look));
    Shown { request, face, rest }
}

/// Pushes it above everything that is there so far, and says how much room the conversation leaves it: as much as it
/// needs while closed, and all of it for what is asked, as that opens by itself.
pub fn pill(app: &App, look: &Look, field: &str, (wide, high): (f32, f32), layer: &mut Vec<El>) -> f32 {
    let shown = shown(app, look);
    let mut stash = stash::badge(app, look).map(|it| surface(look).key("stash-pill").child(it));
    let voice =
        voice::pill(app, look).map(|it| surface(look).key("voice-pill").max_w(wide - 2.0 * GAP).child(it));
    if shown.request.is_none() && shown.face.is_none() && stash.is_none() && voice.is_none() {
        return 0.0;
    }
    // Both come out from behind the field, right where it is.
    if app.offers_anything() || app.stash_open() {
        return ROOM;
    }
    let mut above = Vec::new();
    let most = wide - 2.0 * GAP;
    let body = |it: El| {
        col()
            .key("body")
            .w_full()
            .min_h(0.0)
            .max_h(high * SHARE)
            .shrink()
            .scroll(ScrollSpec::default())
            .child(it)
    };
    let asks = shown.request.filter(|it| !app.chat.is_question_folded(it.1.id)).is_some();
    let pill = if let Some((thread, request, count)) = shown.request {
        let open = asks;
        let head = head(app, look, (thread, request, count), open);
        let inside = open.then(|| body(inside(app, look, thread, request, high, &mut above)));
        // Who else beneath it waits, as only one of them is asked here.
        let others =
            (app.open != Some(thread) && app.waiting_beneath().len() > 1).then(|| beneath::note(app, look));
        let others = others
            .flatten()
            .filter(|_| open)
            .map(|it| col().key("others").w_full().px(8.0).child(it.line(look)));
        let ruled = open || !shown.rest.is_empty();
        let besides = (!shown.rest.is_empty())
            .then(|| col().key("besides").w_full().px(8.0).py(4.0).children(shown.rest));
        let pill = surface(look)
            .w(WIDE.min(most))
            .children(inside)
            .children(others)
            .children(besides)
            .children(ruled.then(|| rule(look)));
        Some(pill.child(head))
    } else {
        shown.face.map(|face| {
            let any = !shown.rest.is_empty();
            let open = any && app.pill_open;
            let list = open.then(|| {
                let lines = col().key("lines").w_full().px(10.0).py(6.0).children(shown.rest);
                body(lines)
            });
            let face = row().key("face").min_w(0.0).center_y().child(face.face(look).grow(1.0));
            let face = face.children(any.then(|| fold(look, open)));
            let pill = surface(look).children(list).children(open.then(|| rule(look)));
            if !open {
                return pill.max_w(most).child(face);
            }
            // A press anywhere else closes it, and still does what it is for.
            pill.w(NARROW.min(most)).child(face.w_full()).on_any_press(|app: &mut App, _, at, _| {
                let inside = (0.0..=at.w).contains(&at.x) && (0.0..=at.h).contains(&at.y);
                app.pill_open &= inside;
            })
        })
    };
    // What is dictated has the place next to the field, and all else moves up for it.
    let beside = voice.is_some() && pill.is_none();
    let line = |key: &str| row().key(key).max_w(wide).min_h(0.0).gap(APART).items_end();
    let below = voice.map(|it| line("voice-line").child(it).children(stash.take_if(|_| beside)));
    let speaks = below.is_some();
    let above_it =
        (pill.is_some() || stash.is_some()).then(|| line("pill-line").children(pill).children(stash));
    let place = col().key("pill-place").max_w(wide).min_h(0.0).gap(APART).items_center();
    let place = place.on_layout_tx(|app: &mut App, [_, _, _, high], tx| {
        if app.asked_high.replace(high) == high {
            tx.live_only();
        }
    });
    let place = place.children(above_it).children(below);
    layer.push(place.anchored_fit(field, Side::Top, Align::Center, GAP).anchored_flip(false));
    layer.extend(above);
    let least = if speaks { ROOM + APART + HIGH } else { ROOM };
    if asks || !app.pill_open { ROOM.max(app.asked_high.get() + GAP) } else { least }
}

fn surface(look: &Look) -> El {
    let t = &look.theme.t;
    col()
        .key("pill")
        .min_h(0.0)
        .min_w(0.0)
        .shrink()
        .radius(HIGH / 2.0)
        .fill(t.card.alpha(0.86))
        .backdrop_blur(16.0)
        .border(1.0, t.foreground.alpha(0.1))
}

fn rule(look: &Look) -> El {
    let line = col().key("rule").w_full().h(1.0).fill(look.theme.t.foreground.alpha(0.09));
    row().key("rule-place").w_full().px(10.0).child(line)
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

/// What is asked for and which of how many it is. A press folds the rest away.
fn head(app: &App, look: &Look, asked: (ThreadId, &Request, (usize, usize)), open: bool) -> El {
    let (thread, request, (at, count)) = asked;
    if let RequestKind::Question { .. } = &request.kind {
        return question::head(app, look).unwrap_or_else(row);
    }
    let (t, texts, id) = (&look.theme.t, look.texts, request.id);
    let (glyph, title): (&'static Icon, _) = match &request.kind {
        RequestKind::Secret(_) => (&icons::KEY_ROUND, texts.awaits_answer),
        RequestKind::Plan { .. } => (&icons::LIST_TODO, texts.plan_waits),
        _ => (&icons::SHIELD, approval::title(request, texts)),
    };
    let from = (app.open != Some(thread)).then(|| app.state.threads.get(&thread)).flatten();
    let named = from.map_or(title.to_owned(), |it| texts.approval_from.replacen("{}", &it.title, 1));
    let small = |it: String| text(it).font(font::SMALL).color(t.muted_foreground);
    let says = if open { texts.hide_request } else { texts.show_request };
    let sign = if open { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_UP };
    row()
        .key("head")
        .w_full()
        .h(HIGH)
        .px(13.0)
        .gap(8.0)
        .center_y()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{named}. {says}"))
        .expanded(open)
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .keeps_focus()
        .child(icon(glyph, 14.0).key("sign").color(t.warning_foreground).a11y_hidden())
        .child(text(title).key("title").font(font::SMALL_MEDIUM).color(t.foreground))
        .children(from.map(|it| small(it.title.clone()).key("from").truncate().shrink()))
        .child(rune::spacer())
        .children((count > 1).then(|| small(format!("{at}/{count}")).key("count")))
        .child(icon(sign, 12.0).color(t.muted_foreground).a11y_hidden())
        .on_press(move |app: &mut App| app.chat.fold_question(id))
}

fn inside(app: &App, look: &Look, thread: ThreadId, request: &Request, high: f32, above: &mut Vec<El>) -> El {
    match &request.kind {
        RequestKind::Question { .. } => question::panel(app, look, high).unwrap_or_else(col),
        RequestKind::Plan { plan: said } => {
            approval::menus(app, look, thread, above);
            col().w_full().padding(6.0).child(plan::card(app, look, request.id, said))
        }
        RequestKind::Secret(_) => {
            wishes::menus(app, look, request, above);
            wishes::card(app, look, request)
        }
        RequestKind::Permission { .. } => approval::body(app, look, request, above),
    }
}

/// That the agent works, and for how long.
fn activity(app: &App, look: &Look) -> Option<Note> {
    let texts = look.texts;
    let plan = |it: &Request| matches!(it.kind, RequestKind::Plan { .. });
    if app.open.is_some_and(|it| app.state.requests_of(it).any(plan)) {
        // It is read and answered in the conversation.
        let sign = (&icons::LIST_TODO, look.theme.t.info_foreground);
        return Some(Note::new("plan", sign, texts.plan_waits));
    }
    let turn = app.open.filter(|_| app.chat.working()).and_then(|it| app.state.active_turn(it))?;
    // Whole seconds, so that it does not jitter.
    let took = (app.now.saturating_sub(turn.started) / 1000).max(1) * 1000;
    let does = app.chat.lasting(texts, app.now, LASTS);
    let note =
        Note::new("working", plain(look, &icons::CLOCK), does.unwrap_or_else(|| texts.works.to_owned()));
    let note = Note { sign: working(look, look.theme.t.muted_foreground), ..note };
    Some(note.detail(duration(texts, took)))
}

/// How far the agent is with its list.
fn tasks(app: &App, look: &Look) -> Option<El> {
    use crucible_chat::Mark;
    let todos = app.chat.todos();
    let done = todos.iter().filter(|it| it.mark == Mark::Done).count();
    let of = |mark| todos.iter().find(|it| it.mark == mark);
    let now = of(Mark::Current).or(of(Mark::Open))?;
    let said = format!("{} {done}/{}", look.texts.tasks, todos.len());
    let note = Note::new("tasks", plain(look, &icons::LIST_TODO), said);
    Some(note.detail(now.text.replace('`', "")).line(look))
}
