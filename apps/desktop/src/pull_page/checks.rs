//! The checks of a pull request, and what the log of one says about its failure.

use crucible_kit::{Button, Kind, Look, Size, spinner};
use crucible_proto::{Check, Pull, PullAct, PullDetail};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, ScrollSpec, TextStyle, Tx, col, row, spacer, text};

use super::log::{Excerpt, is_failure};
use super::{SIDE, Stand, asks, chosen_check, has_log, line, open_on, ordered, scrolls, small};
use crate::app::App;
use crate::pulls::Start;
use crate::reason;

const LOG: TextStyle = TextStyle::new(11.0, 400.0).mono().lh(16.0);
/// How wide a letter of a log is.
const LETTER: f32 = 6.62;
const HIGHEST: f32 = 480.0;
/// The room that a scrollbar would take, kept free at both sides.
const GUTTER: f32 = 6.0;

pub fn checks(app: &App, pull: &Pull, detail: &PullDetail, look: &Look) -> El {
    let (muted, texts) = (look.theme.t.muted_foreground, look.texts);
    let note =
        |said: &str| row().key("note").w_full().px(SIDE + GUTTER).py(12.0).child(small(said, muted).wrap());
    let all = ordered(&detail.checks);
    if all.is_empty() {
        return scrolls("checks", [note(texts.checks_none_said)]);
    }
    let chosen = chosen_check(app);
    let rows = all.iter().enumerate().map(|(at, it)| line_of(at, it, chosen == Some(*it), look));
    let list =
        col().key("list").w_full().px(8.0 + GUTTER).pt(8.0).role("list").label(texts.checks).children(rows);
    let below = match chosen {
        Some(it) => one(app, pull, detail, it, look),
        None => note(texts.pick_check),
    };
    scrolls("checks", [list, below, row().key("room").h(96.0)])
}

fn line_of(at: usize, it: &Check, on: bool, look: &Look) -> El {
    let (t, stand, name) = (&look.theme.t, Stand::of(it), it.name.clone());
    let row = row()
        .key(format!("check-{at}"))
        .w_full()
        .min_h(32.0)
        .px(8.0)
        .py(6.0)
        .gap(8.0)
        .center_y()
        .radius(6.0)
        .hover(t.foreground.alpha(0.06))
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{}: {}", it.name, stand.words(look)))
        .a11y_selected(on)
        .focusable(true)
        .focus_ring(2.0, -2.0, look.focus)
        .child(stand.sign(look))
        .child(small(it.name.clone(), t.foreground).key("name").wrap_anywhere().w(0.0).grow(1.0))
        .child(small(stand.words(look), t.muted_foreground).key("stand"))
        .on_press(move |app: &mut App| app.show_check(name.clone()));
    if on { row.fill(t.foreground.alpha(0.10)) } else { row }
}

fn one(app: &App, pull: &Pull, detail: &PullDetail, it: &Check, look: &Look) -> El {
    let (t, texts, stand) = (&look.theme.t, look.texts, Stand::of(it));
    let muted = t.muted_foreground;
    let log = app.pulls.log.as_ref().filter(|log| Some(&log.0) == it.url.as_ref() && has_log(it));
    let read = log.and_then(|it| it.1.as_ref());
    let excerpt = read.and_then(|it| it.as_ref().ok()).map(|it| Excerpt::of(it));
    let step = excerpt.as_ref().and_then(|it| it.step).filter(|_| stand.failed());
    let step = step.map(|step| {
        let step = text(step.to_owned()).key("name").font(font::SMALL.mono()).color(t.foreground);
        let step = step.truncate().shrink();
        row().key("step").w_full().gap(4.0).child(small(texts.failed_in, muted)).child(step)
    });
    let name = text(it.name.clone()).key("name").font(font::UI_MEDIUM).color(t.foreground).wrap_anywhere();
    let words = col()
        .key("words")
        .grow(1.0)
        .w(0.0)
        .child(name.role("heading"))
        .child(small(stand.words(look), muted).key("stand"))
        .children(step);
    let head = row()
        .key("head")
        .w_full()
        .gap(8.0)
        .items_start()
        .child(row().h(20.0).center_y().child(stand.sign(look)))
        .child(words);
    let body = if !has_log(it) {
        let said = match stand {
            Stand::Running | Stand::Waits => texts.log_later,
            _ if pull.url.contains("/pull/") => texts.log_no_job,
            _ => texts.log_none,
        };
        small(said, muted).wrap().key("no-log")
    } else {
        match (read, &excerpt) {
            (Some(Err(failure)), _) => {
                let retry = Button::new(texts.retry).kind(Kind::Ghost).size(Size::Xs);
                let url = it.url.clone().unwrap_or_default();
                let retry = retry.build(look, move |app: &mut App| app.read_log(url.clone())).key("retry");
                let said = small(reason::said(failure, texts), t.destructive).wrap().shrink();
                row().key("failed").w_full().gap(8.0).center_y().child(said).child(retry)
            }
            (_, Some(excerpt)) => log_body(app, it, excerpt, look),
            _ => row()
                .key("reading")
                .gap(8.0)
                .center_y()
                .role("status")
                .child(spinner(look, 14.0, muted).a11y_hidden())
                .child(small(texts.reading_log, muted)),
        }
    };
    let waits = has_log(it) && read.is_none();
    col()
        .key("check")
        .w_full()
        .mt(8.0)
        .px(SIDE + GUTTER)
        .pt(13.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], line(look))
        .role("region")
        .label(it.name.clone())
        .child(head)
        .child(acts(app, pull, detail, it, waits, look).mt(8.0))
        .child(body.mt(12.0))
}

fn acts(app: &App, pull: &Pull, detail: &PullDetail, it: &Check, waits: bool, look: &Look) -> El {
    let (texts, failed) = (look.texts, Stand::of(it).failed());
    let button = |words: &'static str, glyph| Button::new(words).glyph(glyph).sign_size(12.0).size(Size::Xs);
    let fix = failed.then(|| {
        let busy = app.pulls.starting.is_some();
        let words = match app.pull_beside_chat() {
            _ if busy => texts.preparing,
            true => texts.fix_here,
            false => texts.fix_it,
        };
        let it = it.clone();
        let fix = button(words, &icons::HAMMER).kind(Kind::Outline).enabled(!busy && !waits);
        fix.build(look, move |app: &mut App, tx: &mut Tx| {
            let known = app.pulls.log.as_ref().filter(|log| Some(&log.0) == it.url.as_ref());
            let log = known.and_then(|it| it.1.as_ref()?.as_ref().ok()).cloned();
            let write = |about: &asks::About| {
                let excerpt = log.as_deref().map(Excerpt::of);
                asks::check(about, &it, excerpt.as_ref())
            };
            app.hand_pull_over(Start::Work, write, tx);
        })
        .key("fix")
    });
    let rerun = it.url.clone().filter(|_| failed && detail.can.rerun).map(|url| {
        let act = PullAct::Rerun { url };
        let busy = app.pulls.acting.as_ref() == Some(&act);
        let again = button(texts.rerun_check, &icons::ROTATE_CW).kind(Kind::Ghost);
        let again = again.enabled(app.pulls.acting.is_none());
        let again = if busy {
            let sign = spinner(look, 12.0, look.theme.t.muted_foreground);
            Button::new(texts.rerun_check).before(sign).kind(Kind::Ghost).size(Size::Xs).enabled(false)
        } else {
            again
        };
        again.build(look, move |app: &mut App| app.act_on_pull(act.clone())).key("rerun")
    });
    let words = open_on(&pull.url, look);
    let open = it.url.clone().map(|url| {
        let open = Button::new(&words).glyph(&icons::EXTERNAL_LINK).sign_size(12.0).size(Size::Xs);
        let open = open.kind(Kind::GhostMuted);
        open.build(look, move |_: &mut App, tx: &mut Tx| drop(tx.open_url(&url))).key("open")
    });
    row().key("acts").w_full().gap(4.0).center_y().flex_wrap().children(fix).children(rerun).children(open)
}

fn log_body(app: &App, it: &Check, log: &Excerpt, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let muted = t.muted_foreground;
    if log.lines.is_empty() {
        return small(texts.log_empty, muted).key("empty");
    }
    let title = |said: &str| text(said.to_owned()).font(font::SMALL_MEDIUM).color(muted).role("heading");
    let places = log.places();
    let named = (!places.is_empty() && Stand::of(it).failed()).then(|| {
        let places = places.into_iter().map(|(path, line)| {
            let said = line.map_or_else(|| path.clone(), |it| format!("{path}:{it}"));
            row()
                .key(format!("place-{said}"))
                .min_h(size::TARGET)
                .max_w_full()
                .center_y()
                .hover_group()
                .cursor(Cursor::Pointer)
                .role("link")
                .label(said.clone())
                .radius(size::SMALL_RADIUS)
                .focusable(true)
                .focus_ring(2.0, 0.0, look.focus)
                .child(
                    text(said)
                        .font(font::SMALL.mono())
                        .color(muted)
                        .group_color(t.foreground)
                        .border_sides([0.0, 0.0, 1.0, 0.0], muted.alpha(muted.a * 0.4))
                        .truncate(),
                )
                .on_press(move |app: &mut App| app.seek_file(path.clone()))
        });
        col().key("places").w_full().items_start().child(title(texts.files_where_failed)).children(places)
    });
    let quiet = |words: &'static str| Button::new(words).kind(Kind::GhostMuted).size(Size::Xs);
    let whole = app.pulls.whole_log || log.is_whole();
    let url = it.url.clone().unwrap_or_default();
    let again = quiet(texts.refresh_log).build(look, move |app: &mut App| app.read_log(url.clone()));
    let turn = (!log.is_whole()).then(|| {
        let words = if app.pulls.whole_log { texts.show_where_failed } else { texts.show_whole_log };
        quiet(words).build(look, |app: &mut App| app.pulls.whole_log = !app.pulls.whole_log).key("whole")
    });
    let head = row()
        .key("head")
        .w_full()
        .gap(8.0)
        .center_y()
        .child(title(if whole { texts.log_name } else { texts.where_failed }))
        .child(spacer())
        .child(again.key("again"))
        .children(turn);
    let frame = col()
        .key("log")
        .w_full()
        .radius(6.0)
        .border(1.0, line(look))
        .fill(t.muted.alpha(t.muted.a * 0.4))
        .role("group")
        .label(texts.log_name)
        .scroll(ScrollSpec::default());
    let shown = if app.pulls.whole_log && !log.is_whole() {
        let words = text(log.lines.join("\n")).key("text").font(LOG).color(t.foreground).selectable(true);
        frame.max_h(HIGHEST).child(row().px(9.0).py(9.0).child(words))
    } else {
        excerpt(frame, log, look)
    };
    let part = col().key("part").w_full().gap(4.0).child(head).child(shown);
    col().key("body").w_full().gap(12.0).children(named).child(part)
}

/// The lines around each failure, with their numbers.
fn excerpt(frame: El, log: &Excerpt, look: &Look) -> El {
    let t = &look.theme.t;
    let digits = log.lines.len().to_string().len();
    #[expect(clippy::cast_precision_loss, reason = "A number has few digits")]
    let wide = digits as f32 * LETTER;
    let gap = |at: usize| {
        let dots = text("…").font(LOG).color(t.muted_foreground).a11y_hidden();
        row().key(format!("gap-{at}")).px(9.0).child(dots)
    };
    let mut rows = Vec::new();
    let mut end = 0;
    for range in &log.shown {
        if range.start > end {
            rows.push(gap(range.start));
        }
        for at in range.clone() {
            let said = log.lines[at];
            let bad = is_failure(said);
            let ink = if bad { t.destructive_foreground } else { t.foreground };
            let number = text((at + 1).to_string()).key("number").font(LOG).color(t.muted_foreground);
            let row = row()
                .key(format!("line-{at}"))
                .min_h(16.0)
                .px(9.0)
                .gap(12.0)
                .child(row().w(wide).justify_end().child(number).a11y_hidden())
                .child(text(said.to_owned()).key("text").font(LOG).color(ink).selectable(true));
            rows.push(if bad { row.fill(t.destructive.alpha(0.08)) } else { row });
        }
        end = range.end;
    }
    if end < log.lines.len() {
        rows.push(gap(log.lines.len()));
    }
    frame.py(5.0).children(rows)
}
