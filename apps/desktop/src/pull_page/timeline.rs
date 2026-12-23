//! Everything that happened to a pull request, one below the other.

use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::{Discussion, Pull, PullCommit, PullDetail, PullState, Remark, Time};
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, Icon, TextStyle, Tx, col, el, icon, row, spacer, text};

use super::people::{approvals, decision, decision_words, newest_commit};
use super::remarks::{self, Outcome, Said};
use super::{SIDE, activity, line, scrolls, small, summary, who};
use crate::app::App;
use crate::desk::reactions::reactions;
use crate::desk::{On, words};
use crate::overview;
use crate::pull_list::filters::face;
use crate::pull_list::row::good;

const WIDEST: f32 = 768.0;
/// Where what happened starts, right of the line with the signs.
const ASIDE: f32 = 48.0;
const MARK: f32 = 32.0;
const FACE: f32 = 28.0;
const TINY: TextStyle = TextStyle::new(11.0, 400.0).lh(16.0);
const LEAST: TextStyle = TextStyle::new(10.0, 400.0).lh(14.0);
const NAME: TextStyle = TextStyle::new(12.0, 600.0).lh(16.0);

enum Event<'a> {
    Opened(&'a str),
    Ended(PullState),
    Commit(&'a PullCommit),
    Verdict(&'a Remark, Outcome),
    Comments(Vec<&'a Remark>),
    Talk(&'a Discussion),
}

/// All of it, the newest first.
fn events<'a>(pull: &'a Pull, detail: &'a PullDetail, oldest: bool) -> Vec<Event<'a>> {
    let mut all: Vec<(Time, Event)> = Vec::new();
    if let Some(at) = pull.ended {
        all.push((at, Event::Ended(pull.state)));
    }
    for said in Said::all(detail) {
        let first = said.first();
        let event = match (said, Outcome::of(first)) {
            (Said::Talk(it), _) => Event::Talk(it),
            (Said::Remark(it), Some(outcome)) => Event::Verdict(it, outcome),
            (Said::Remark(it), None) => Event::Comments(vec![it]),
        };
        all.push((first.at, event));
    }
    all.extend(detail.commits.iter().rev().map(|it| (it.at, Event::Commit(it))));
    // What is as old as the pull request itself came after it.
    if pull.created > 0 {
        all.push((pull.created, Event::Opened(&pull.author)));
    }
    all.sort_by_key(|it| std::cmp::Reverse(it.0));
    if oldest {
        all.reverse();
    }
    // Comments without anything between them are one row.
    let mut rows: Vec<Event> = Vec::new();
    for (_, event) in all {
        match (rows.last_mut(), event) {
            (Some(Event::Comments(before)), Event::Comments(more)) => before.extend(more),
            (_, event) => rows.push(event),
        }
    }
    rows
}

pub fn timeline(app: &App, pull: &Pull, detail: &PullDetail, look: &Look, layer: &mut Vec<El>) -> El {
    let events = events(pull, detail, app.pulls.oldest_event);
    if events.is_empty() {
        let nothing = summary::nothing(&icons::GIT_PULL_REQUEST_ARROW, look.texts.pull_no_activity, look);
        return scrolls("timeline", [nothing]);
    }
    let newest = newest_commit(detail);
    let rows = events.iter().map(|it| match it {
        Event::Opened(by) => {
            let said = look.texts.pull_was_opened;
            lifecycle(app, "opened", &icons::GIT_PULL_REQUEST_ARROW, Some(by), said, pull.created, look)
        }
        Event::Ended(state) => {
            let (glyph, said) = if *state == PullState::Merged {
                (&icons::GIT_MERGE, look.texts.pull_was_merged)
            } else {
                (&icons::GIT_PULL_REQUEST_CLOSED, look.texts.pull_was_closed)
            };
            lifecycle(app, "ended", glyph, None, said, pull.ended.unwrap_or_default(), look)
        }
        Event::Commit(it) => commit(app, it, detail.can.commits, look),
        Event::Verdict(it, outcome) => verdict(app, it, *outcome, it.at < newest, look, layer),
        Event::Comments(all) => comments(app, all, look, layer),
        Event::Talk(it) => talk(app, it, look, layer),
    });
    let rows: Vec<El> = rows.collect();
    let border = look.theme.t.border;
    let line = el().key("ink").w_full().grow(1.0).fill(border.alpha(border.a * 0.45));
    let line = col().key("line").absolute(15.0, 0.0).w(1.0).h_full().pt(24.0).pb(40.0).child(line);
    let list = col()
        .key("list")
        .w_full()
        .max_w(WIDEST)
        .py(20.0)
        .role("list")
        .label(look.texts.pull_timeline)
        .child(line.a11y_hidden())
        .children(rows);
    // As far from the edges as the bar for scrolling is wide.
    scrolls(
        "timeline",
        [col().key("middle").w_full().grow(1.0).px(SIDE + 6.0).items_center().child(list.grow(1.0))],
    )
}

fn event(key: String, mark: El, body: El) -> El {
    row().key(key).w_full().pl(ASIDE).mb(20.0).role("listitem").child(mark).child(body.w(0.0).grow(1.0))
}

/// The sign on the line, so far down, or in the middle of its row.
fn mark(top: Option<f32>, inner: El, look: &Look) -> El {
    let ground = row().size(MARK, MARK).radius(MARK / 2.0).center().fill(look.theme.card).child(inner);
    match top {
        Some(top) => ground.key("mark").absolute(0.0, top),
        None => col().key("mark").absolute(0.0, 0.0).h_full().justify_center().child(ground),
    }
}

fn person(login: &str, dim: bool, look: &Look) -> El {
    let face = face(look, who(login), FACE);
    if dim { face.opacity(0.45) } else { face }
}

fn name(login: &str, look: &Look) -> El {
    text(who(login).to_owned()).key("author").font(NAME).color(look.theme.t.foreground).truncate().shrink()
}

fn when(app: &App, at: Time, style: TextStyle, look: &Look) -> El {
    let said = overview::ago(at, app.now, look.texts);
    text(said).key("when").font(style).color(look.theme.t.muted_foreground)
}

fn lifecycle(
    app: &App,
    key: &str,
    glyph: &'static Icon,
    by: Option<&str>,
    said: &str,
    at: Time,
    look: &Look,
) -> El {
    let t = &look.theme.t;
    let words = row()
        .key("words")
        .w_full()
        .gap(6.0)
        .center_y()
        .children(by.map(|it| name(it, look)))
        .child(text(said.to_owned()).key("said").font(NAME).color(t.foreground));
    let body = col().w_full().py(6.0).gap(2.0).child(words).child(when(app, at, TINY, look));
    let sign =
        row().size(FACE, FACE).center().child(icon(glyph, 14.0).color(t.muted_foreground).a11y_hidden());
    event(key.to_owned(), mark(None, sign, look), body.key("body"))
}

fn commit(app: &App, it: &PullCommit, can: bool, look: &Look) -> El {
    let t = &look.theme.t;
    let short: String = it.id.chars().take(7).collect();
    let title = text(it.title.clone()).key("title").font(NAME).color(t.foreground).truncate();
    let title = if can { title.group_color(t.primary) } else { title };
    let below = row()
        .key("below")
        .gap(8.0)
        .center_y()
        .child(text(short.clone()).key("id").font(LEAST.mono()).color(t.muted_foreground))
        .child(when(app, it.at, LEAST, look));
    let words = col().key("words").grow(1.0).w(0.0).gap(4.0).child(title).child(below);
    let lines = (it.added + it.removed > 0).then(|| {
        let count = |sign: &'static str, lines: u64, color| {
            text(format!("{sign}{lines}")).key(sign).font(LEAST.mono()).color(color)
        };
        row().key("lines").gap(4.0).child(count("+", it.added, super::grown(look))).child(count(
            "−",
            it.removed,
            look.theme.diff_dots.1,
        ))
    });
    let body = row().key("body").py(6.0).gap(10.0).center_y().child(words).children(lines);
    let sign = if it.author.is_empty() {
        let sign = icon(&icons::GIT_COMMIT_HORIZONTAL, 14.0).color(t.muted_foreground).a11y_hidden();
        row().size(FACE, FACE).center().child(sign)
    } else {
        person(&it.author, false, look)
    };
    let row = event(format!("commit-{}", it.id), mark(None, sign, look), body);
    if !can {
        return row;
    }
    let id = it.id.clone();
    row.role("button")
        .label(look.texts.view_commit.replacen("{}", &short, 1))
        .hover_group()
        .cursor(Cursor::Pointer)
        .radius(4.0)
        .focusable(true)
        .focus_ring(2.0, -2.0, look.focus)
        .on_press(move |app: &mut App| app.show_pull_commit(Some(id.clone())))
}

fn to_host(it: &Remark, look: &Look) -> Option<El> {
    let url = it.url.clone()?;
    let open = Button::sign(&icons::EXTERNAL_LINK, look.texts.open_activity);
    let open = open.kind(Kind::GhostMuted).size(Size::Xs).sign_size(12.0);
    Some(open.build(look, move |_: &mut App, tx: &mut Tx| drop(tx.open_url(&url))).key("open").mr(-4.0))
}

fn verdict(app: &App, it: &Remark, outcome: Outcome, stale: bool, look: &Look, layer: &mut Vec<El>) -> El {
    let muted = look.theme.t.muted_foreground;
    let color = if stale { muted.alpha(muted.a * 0.7) } else { outcome.color(look) };
    let said = text(outcome.did(look)).key("outcome").font(font::SMALL_MEDIUM).color(color);
    let said = if stale { said.label(outcome.stale(look)).help(outcome.stale(look)) } else { said };
    let above = row().key("above").w_full().gap(6.0).center_y().child(name(&it.author, look)).child(said);
    let words = col().key("words").grow(1.0).w(0.0).gap(2.0).child(above).child(when(app, it.at, TINY, look));
    let head = row()
        .key("head")
        .w_full()
        .py(6.0)
        .gap(8.0)
        .center_y()
        .child(words)
        .children(reactions(app, On::Pull, it, look, layer))
        .children(to_host(it, look));
    let body = words::words(app, On::Pull, it, look).map(|it| col().key("said").w_full().pt(12.0).child(it));
    let body = col().key("body").hover_group().child(head).children(body);
    event(format!("verdict-{}", it.id), mark(Some(8.0), person(&it.author, false, look), look), body)
}

/// What somebody said, below the row that unfolds it.
fn card(app: &App, it: &Remark, talk: Option<&Discussion>, look: &Look, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let said = if it.reviews { texts.somebody_reviewed } else { texts.somebody_commented };
    let above = row()
        .key("above")
        .w_full()
        .gap(6.0)
        .center_y()
        .child(name(&it.author, look))
        .child(small(said, t.muted_foreground).key("what"));
    let chat = Button::sign(&icons::MESSAGE_SQUARE_PLUS, look.texts.add_to_chat);
    let chat = chat.kind(Kind::GhostMuted).size(Size::Xs).sign_size(12.0);
    let words = col().key("words").grow(1.0).w(0.0).gap(4.0).child(above).child(when(app, it.at, TINY, look));
    let head = row()
        .key("head")
        .w_full()
        .gap(8.0)
        .center_y()
        .child(words)
        .children(remarks::to_chat(app, it, talk, chat, look))
        .children(talk.map(|it| remarks::settle(app, it, look)))
        .children(reactions(app, On::Pull, it, look, layer))
        .children(to_host(it, look));
    let body =
        words::words(app, On::Pull, it, look).map(|it| col().key("said").w_full().pt(12.0).pb(8.0).child(it));
    col()
        .key(format!("card-{}", it.id))
        .w_full()
        .px(8.0)
        .py(8.0)
        .hover_group()
        .role("article")
        .child(head)
        .children(body)
}

fn chevron(open: bool, look: &Look) -> El {
    let glyph = if open { &icons::CHEVRON_UP } else { &icons::CHEVRON_DOWN };
    icon(glyph, 14.0).color(look.theme.t.muted_foreground).a11y_hidden()
}

fn comments(app: &App, all: &[&Remark], look: &Look, layer: &mut Vec<El>) -> El {
    let (t, texts, first) = (&look.theme.t, look.texts, all[0]);
    let part = format!("comments-{}", first.id);
    let open = app.pulls.desk.is_open(&part, false);
    let mut authors: Vec<&str> = all.iter().map(|it| it.author.as_str()).collect();
    authors.sort_unstable();
    authors.dedup();
    let below = format!("{} · {}", (texts.authors)(authors.len()), overview::ago(first.at, app.now, texts));
    let count = (texts.comments)(all.len());
    let ink = if open { t.foreground } else { t.muted_foreground };
    let words = col()
        .key("words")
        .grow(1.0)
        .w(0.0)
        .child(text(count.clone()).key("count").font(NAME).color(ink))
        .child(text(below.clone()).key("below").font(LEAST).color(t.muted_foreground).truncate());
    let turn = {
        let part = part.clone();
        move |app: &mut App| app.pulls.desk.turn(&part)
    };
    let head = row()
        .key("turn")
        .w_full()
        .py(8.0)
        .gap(12.0)
        .center_y()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{count}, {below}"))
        .expanded(open)
        .radius(4.0)
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .hover_group()
        .child(words)
        .child(chevron(open, look))
        .on_press(turn);
    let head = if open { head } else { head.group_opacity(0.55, 1.0) };
    let cards = open.then(|| {
        let cards: Vec<El> = all.iter().map(|it| card(app, it, None, look, layer)).collect();
        col().key("cards").w_full().pt(4.0).gap(4.0).children(cards)
    });
    let body = col().key("body").child(head).children(cards);
    event(part, mark(Some(8.0), person(&first.author, !open, look), look), body)
}

fn talk(app: &App, it: &Discussion, look: &Look, layer: &mut Vec<El>) -> El {
    let (t, texts, first) = (&look.theme.t, look.texts, &it.remarks[0]);
    let part = format!("talk-{}", it.id);
    let done = it.settled || first.dismissed;
    let open = app.pulls.desk.is_open(&part, !done);
    let muted = t.muted_foreground;
    let word = |key: &'static str, said: &str, color| {
        text(said.to_owned()).key(key).font(TextStyle::new(11.0, 500.0).lh(16.0)).color(color)
    };
    let place = format!("{}:{}", it.path, it.line);
    let settled = it.settled.then(|| {
        let ink = t.success_foreground;
        let sign = icon(&icons::CIRCLE_CHECK, 12.0).color(ink).a11y_hidden();
        row().key("settled").gap(4.0).center_y().child(sign).child(word("words", texts.resolved, ink))
    });
    let short = (!open).then(|| {
        let more = it.remarks.len() - 1;
        let mut said = format!("· {}", who(&first.author));
        if more > 0 {
            said = format!("{said} · {}", (texts.replies)(more));
        }
        text(said).key("short").font(TINY).color(muted)
    });
    let turn = {
        let part = part.clone();
        move |app: &mut App| app.pulls.desk.turn(&part)
    };
    let head = row()
        .key("turn")
        .w_full()
        .min_h(32.0)
        .px(8.0)
        .py(8.0)
        .gap(8.0)
        .center_y()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(place.clone())
        .expanded(open)
        .radius(4.0)
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .hover_group()
        .child(icon(&icons::FILE_CODE_CORNER, 12.0).color(muted).a11y_hidden())
        .child(
            text(place)
                .key("place")
                .font(TINY.mono())
                .color(muted)
                .group_color(t.foreground)
                .truncate()
                .shrink(),
        )
        .children(settled)
        .children(first.dismissed.then(|| word("dismissed", texts.review_dismissed, muted)))
        .children(it.outdated.then(|| word("outdated", texts.discussion_outdated, muted)))
        .children(short)
        .child(spacer())
        .child(chevron(open, look))
        .on_press(turn);
    let cards = open.then(|| {
        let answers: Vec<El> = it.remarks.iter().skip(1).map(|it| card(app, it, None, look, layer)).collect();
        let answers = (!answers.is_empty()).then(|| {
            let edge = [0.0, 0.0, 0.0, 1.0];
            let answers = col()
                .key("answers")
                .w(0.0)
                .grow(1.0)
                .pl(12.0)
                .gap(4.0)
                .border_sides(edge, line(look))
                .children(answers);
            row().key("indent").w_full().pl(8.0).child(answers)
        });
        col().key("cards").w_full().child(card(app, first, Some(it), look, layer)).children(answers)
    });
    let body = col().key("body").child(head).children(cards);
    event(part, mark(Some(0.0), person(&first.author, !open, look), look), body)
}

/// How wide both counts get with the gap after them.
const COUNTS: f32 = 80.0;
/// What stands between the counts, and the picture of a decision with its gap.
const DOT: f32 = 16.0;
const GLYPH: f32 = 18.0;

/// How much there is, and in which order, as far as there is room beside the tabs.
pub fn counts(app: &App, pull: &Pull, detail: &PullDetail, look: &Look, room: f32) -> El {
    let (muted, texts) = (look.theme.t.muted_foreground, look.texts);
    let said: usize = Said::all(detail).iter().map(Said::count).sum();
    let count = |key: &str, glyph: &'static Icon, count: usize, words: String, color: Color| {
        row()
            .key(key.to_owned())
            .gap(4.0)
            .center_y()
            .role("img")
            .label(words.clone())
            .help(words)
            .child(icon(glyph, 12.0).color(color).a11y_hidden())
            .child(text(count.to_string()).font(TINY).color(color))
    };
    let approve = approvals(detail);
    let decided = match pull.review {
        Some(it) => {
            let shown = decision(it, TINY, muted, look);
            let words = rune::text::measure(decision_words(it, look), &[], TINY, None).0;
            Some((shown, GLYPH + words))
        }
        None if approve > 0 => {
            let color = good(look);
            let shown = count("approvals", &icons::CHECK, approve, (texts.approvals)(approve), color);
            Some((shown, GLYPH + 8.0))
        }
        None => None,
    };
    let named = COUNTS + activity::order_wide(app.pulls.oldest_event, look);
    // What the reviews come to is left out first.
    let decided = decided.filter(|it| room >= named + DOT + it.1);
    let dot = || text("·").font(TINY).color(muted.alpha(muted.a * 0.5)).a11y_hidden();
    let counts = (room >= COUNTS + size::TARGET).then(|| {
        let commits = detail.commits.len();
        row()
            .key("counts")
            .gap(6.0)
            .center_y()
            .child(count("comments", &icons::MESSAGE_SQUARE, said, (texts.comments)(said), muted))
            .child(dot())
            .child(count(
                "commits",
                &icons::GIT_COMMIT_HORIZONTAL,
                commits,
                (texts.commits_count)(commits),
                muted,
            ))
            .children(decided.map(|it| row().key("decided").gap(6.0).center_y().child(dot()).child(it.0)))
    });
    let words = [texts.show_oldest_activity, texts.show_newest_activity];
    let order = activity::order(app.pulls.oldest_event, room >= named, words, look, |app| {
        app.pulls.oldest_event = !app.pulls.oldest_event;
    });
    row().key("beside").gap(8.0).center_y().children(counts).child(order)
}
