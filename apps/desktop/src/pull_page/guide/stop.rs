//! One stop of a guide: what it is about, the code it shows, and what is left to ask.

use std::f32::consts::FRAC_PI_2;

use crucible_diff::Access;
use crucible_kit::{Button, Kind, Look, Size, keycaps};
use crucible_proto::{Attention, Excerpt, Guide, Stop, Weighs};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, TextStyle, Tx, col, icon, row, spacer, text};

use super::{BESIDE, ROOMY, edged, notes, prose, rail};
use crate::app::App;
use crate::guides::{Tour, others};
use crate::pull_page::{asks, code, line, small};
use crate::pulls::Start;

/// How wide the title and the summary get.
const WORDS: f32 = 960.0;
/// Below this there is only room for what matters most.
const NARROW: f32 = 480.0;

pub fn stop(app: &App, guide: &Guide, stop: &Stop, tour: &Tour, look: &Look, wide: f32) -> El {
    let own = notes::notes(stop, look);
    let (aside, below) = if wide >= ROOMY { (own, None) } else { (None, own) };
    let listed = (wide < BESIDE && app.guides.listed)
        .then(|| col().key("stops").w_full().pt(12.0).child(rail::rail(guide, tour, false, look).w_full()));
    let head = col().key("top").w_full().child(head(app, guide, tour, look, wide)).children(listed);
    let excerpts = stop.excerpts.iter().enumerate().map(|(at, it)| excerpt(app, at, it, look));
    let excerpts: Vec<El> = excerpts.collect();
    let excerpts =
        (!excerpts.is_empty()).then(|| col().key("excerpts").w_full().gap(16.0).children(excerpts));
    let article = col()
        .key("article")
        .w(0.0)
        .grow(1.0)
        .gap(20.0)
        .child(head)
        .child(words(stop, look))
        .children(stop.attention.as_ref().map(|it| attention(it, look)))
        .children(excerpts)
        .children(below)
        .children(files(app, stop, look, wide))
        .child(questions(guide, stop, tour.at, look))
        .child(foot(guide, tour, look));
    let aside = aside.map(|it| col().key("aside").w(320.0).sticky_top(16.0).child(it));
    row().key("stop").w_full().gap(32.0).items_start().child(article).children(aside)
}

fn head(app: &App, guide: &Guide, tour: &Tour, look: &Look, wide: f32) -> El {
    let (muted, texts) = (look.theme.t.muted_foreground, look.texts);
    let count = texts.stop_of.replacen("{}", &(tour.at + 1).to_string(), 1);
    let count = count.replacen("{}", &guide.stops.len().to_string(), 1);
    let place = if wide >= BESIDE {
        small(count, muted)
    } else {
        let open = app.guides.listed;
        let glyph = if open { &icons::CHEVRON_UP } else { &icons::CHEVRON_DOWN };
        Button::new(&count)
            .kind(Kind::GhostMuted)
            .size(Size::Xs)
            .after(glyph)
            .build(look, |app: &mut App| app.guides.listed = !app.guides.listed)
            .expanded(open)
    };
    let step = |glyph, said, on: bool, can: bool| {
        let step = Button::sign(glyph, said).kind(Kind::Outline).size(Size::Xs).enabled(can);
        step.build(look, move |app: &mut App| app.step_guide(on))
    };
    let back = step(&icons::CHEVRON_UP, texts.previous_stop, false, tour.at > 0);
    let next = step(&icons::CHEVRON_DOWN, texts.next_stop, true, tour.at + 1 < guide.stops.len());
    let keys = (wide >= NARROW).then(|| keycaps(look, &["J".into(), "K".into()]).key("keys").a11y_hidden());
    let steps = row().key("steps").gap(4.0).center_y().child(back.key("back")).child(next.key("next"));
    let steps = steps.children(keys);
    row().key("head").w_full().gap(8.0).center_y().child(place.key("place")).child(spacer()).child(steps)
}

fn words(stop: &Stop, look: &Look) -> El {
    let t = &look.theme.t;
    let title = text(stop.title.clone()).key("title").font(TextStyle::new(18.0, 600.0).lh(28.0));
    let title = title.color(t.foreground).wrap().selectable(true).role("heading");
    let summary = (!stop.summary.trim().is_empty())
        .then(|| prose("summary", &stop.summary, font::UI, t.muted_foreground, look));
    col().key("words").w_full().max_w(WORDS).gap(8.0).child(title).children(summary)
}

/// What only a person can decide.
fn attention(it: &Attention, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let title = match it.kind {
        Weighs::Tradeoff => texts.weighs_tradeoff,
        Weighs::Contract => texts.weighs_contract,
        Weighs::Product => texts.weighs_product,
        Weighs::Risk => texts.weighs_risk,
        Weighs::Accessibility => texts.weighs_accessibility,
    };
    let fill = if look.theme.dark { t.input.alpha(t.input.a * 0.32) } else { rune::Color::TRANSPARENT };
    let sign = icon(&icons::EYE, size::ICON).color(t.muted_foreground).a11y_hidden();
    let said = col()
        .key("said")
        .w(0.0)
        .grow(1.0)
        .gap(2.0)
        .child(text(title).key("title").font(font::UI_MEDIUM).color(t.foreground))
        .child(prose("attention", &it.note, font::UI, t.muted_foreground, look));
    row()
        .key("attention")
        .w_full()
        .px(14.0)
        .py(12.0)
        .gap(8.0)
        .items_start()
        .radius(size::CARD_RADIUS)
        .border(1.0, t.border)
        .fill(fill)
        .role("note")
        .child(row().h(20.0).center_y().child(sign))
        .child(said)
}

fn excerpt(app: &App, at: usize, it: &Excerpt, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let caption = (!it.caption.trim().is_empty())
        .then(|| prose(&format!("caption-{at}"), &it.caption, font::SMALL, t.muted_foreground, look));
    let access = Access { piece: Some(at), ..code::FILES };
    let shown = crucible_diff::excerpt(app, look, access, |app: &mut App, path: &str, _: &mut Tx| {
        app.seek_file(path.to_owned());
    });
    let shown = shown.unwrap_or_else(|| {
        if is_loading(app) {
            let said = texts.path_loading.replacen("{}", &it.path, 1);
            let said = small(said, t.muted_foreground).truncate().shrink();
            return edged(row().w_full().px(12.0).py(8.0), look).child(said);
        }
        let said = texts.lines_not_there.replacen("{}", &it.path, 1);
        let said = said.replacen("{}", &it.from.to_string(), 1).replacen("{}", &it.to.to_string(), 1);
        let path = it.path.clone();
        let open = Button::new(texts.open_code).kind(Kind::Outline).size(Size::Xs);
        let open = open.build(look, move |app: &mut App| app.seek_file(path.clone()));
        edged(row().w_full().px(12.0).py(8.0).gap(12.0).center_y(), look)
            .child(small(said, t.muted_foreground).truncate().shrink())
            .child(spacer())
            .child(open.key("open"))
    });
    col().key(format!("excerpt-{at}")).w_full().gap(6.0).children(caption).child(shown.key("lines"))
}

fn is_loading(app: &App) -> bool {
    app.pulls.files.totals().is_none() && app.pulls.files_failed.is_none()
}

/// What else changed here. Each opens below its name.
fn files(app: &App, stop: &Stop, look: &Look, wide: f32) -> Option<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let mono = TextStyle { size: 12.0, line_height: 16.0, ..look.theme.fonts.code };
    let rows = others(stop).enumerate().map(|(at, it)| {
        let piece = stop.excerpts.len() + at;
        let open = app.guides.open.contains(&it.path);
        let arrow = icon(&icons::CHEVRON_RIGHT, 14.0).color(t.muted_foreground).a11y_hidden();
        let arrow = if open { arrow.rotate(FRAC_PI_2) } else { arrow };
        let note = (wide >= NARROW && !it.note.trim().is_empty())
            .then(|| small(plain(&it.note), t.muted_foreground).key("note").truncate().shrink());
        let sums = app.pulls.files.piece_sums(piece).map(|(added, removed)| {
            let sum = |key: &str, said: String, ink| text(said).key(key.to_owned()).font(mono).color(ink);
            let added = sum("added", format!("+{added}"), look.theme.added);
            let sums = row().key("sums").gap(4.0).child(added);
            sums.child(sum("removed", format!("−{removed}"), look.theme.diff_dots.1))
        });
        let path = it.path.clone();
        let head = row()
            .key("head")
            .w_full()
            .px(12.0)
            .py(8.0)
            .gap(8.0)
            .center_y()
            .cursor(Cursor::Pointer)
            .role("button")
            .label(it.path.clone())
            .expanded(open)
            .focusable(true)
            .focus_ring(2.0, -2.0, look.focus)
            .hover_fill(t.accent.alpha(t.accent.a * 0.5))
            .child(arrow)
            .child(icon(&icons::FILE, 14.0).color(t.muted_foreground).a11y_hidden())
            .child(text(it.path.clone()).key("path").font(mono).color(t.foreground).truncate().shrink())
            .child(spacer())
            .children(note)
            .children(sums)
            .on_press(move |app: &mut App| {
                if !app.guides.open.remove(&path) {
                    app.guides.open.insert(path.clone());
                }
            });
        let edge = [if at > 0 { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0];
        let body = open.then(|| {
            let body = col().key("body").w_full().border_sides([1.0, 0.0, 0.0, 0.0], line(look));
            if app.pulls.files.has_piece(piece) {
                let access = Access { piece: Some(piece), ..code::FILES };
                return body.child(crucible_diff::whole_file(app, look, access));
            }
            let said = if is_loading(app) { texts.diff_loading } else { texts.file_not_there };
            body.child(small(said, t.muted_foreground).px(12.0).py(8.0))
        });
        let row = col().key(format!("file-{at}")).w_full().border_sides(edge, line(look));
        row.child(head).children(body)
    });
    let rows: Vec<El> = rows.collect();
    if rows.is_empty() {
        return None;
    }
    let title = if stop.excerpts.is_empty() { texts.stop_files_only } else { texts.stop_files_too };
    let title = text(title).key("title").font(font::SMALL_MEDIUM).color(t.muted_foreground);
    let list = edged(col().key("list").w_full(), look).clip_rounded(8.0).children(rows);
    Some(col().key("files").w_full().gap(6.0).child(title).child(list))
}

/// Words that stand on one line, without the signs of code.
fn plain(said: &str) -> String {
    said.replace('`', "").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Each begins a thread about this stop, where the user sends it.
fn questions(guide: &Guide, stop: &Stop, at: usize, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let ask = |question: String| {
        let (stop, count) = (stop.clone(), guide.stops.len());
        move |app: &mut App, tx: &mut Tx| {
            let write = |about: &asks::About| asks::stop(about, &stop, (at, count), &question);
            app.hand_pull_over(Start::Ask, write, tx);
        }
    };
    let title = (!stop.questions.is_empty())
        .then(|| text(texts.stop_questions).key("title").font(font::SMALL_MEDIUM).color(t.muted_foreground));
    let sign = || icon(&icons::MESSAGE_CIRCLE_QUESTION_MARK, 14.0).color(t.muted_foreground).a11y_hidden();
    let rows = stop.questions.iter().enumerate().map(|(at, it)| {
        let said = text(plain(it)).key("said").font(font::UI).color(t.foreground).wrap().shrink();
        edged(row().key(format!("question-{at}")), look)
            .px(12.0)
            .py(6.0)
            .gap(8.0)
            .items_start()
            .cursor(Cursor::Pointer)
            .role("button")
            .label(texts.ask_agent_this.replacen("{}", it, 1))
            .focusable(true)
            .focus_ring(2.0, -2.0, look.focus)
            .hover_fill(t.accent.alpha(t.accent.a * 0.5))
            .child(row().h(20.0).center_y().child(sign()))
            .child(said)
            .on_press(ask(it.clone()))
    });
    let own = Button::new(texts.ask_about_stop)
        .glyph(&icons::MESSAGE_CIRCLE_QUESTION_MARK)
        .kind(Kind::GhostMuted)
        .size(Size::Sm)
        .build(look, ask(String::new()));
    let list = col().key("list").w_full().gap(6.0).items_start().children(rows.collect::<Vec<_>>());
    col().key("questions").w_full().gap(6.0).children(title).child(list.child(own.key("own")))
}

fn foot(guide: &Guide, tour: &Tour, look: &Look) -> El {
    let texts = look.texts;
    let on = match guide.stops.get(tour.at + 1) {
        Some(next) => Button::new(&texts.stop_after.replacen("{}", &next.title, 1))
            .kind(Kind::Main)
            .after(&icons::ARROW_RIGHT)
            .build(look, |app: &mut App| app.step_guide(true)),
        None => Button::new(texts.finish_review)
            .kind(Kind::Main)
            .glyph(&icons::MESSAGE_SQUARE)
            .build(look, |app: &mut App| app.end_guide()),
    };
    row()
        .key("foot")
        .w_full()
        .pt(16.0)
        .justify_end()
        .border_sides([1.0, 0.0, 0.0, 0.0], line(look))
        .child(on.key("on").max_w(480.0))
}
