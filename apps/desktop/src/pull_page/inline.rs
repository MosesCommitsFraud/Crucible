//! The discussions of a pull request below their lines in its changes.

use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::{Discussion, Remark};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, ScrollSpec, col, icon, row, spacer, text};

use super::remarks::{answer, fix, identity, settle, to_answer, to_chat};
use super::{SIDE, asks, line, small};
use crate::app::App;
use crate::desk::panel::who;
use crate::desk::{On, words};
use crate::pull_list::filters::face;

/// The part that lists the discussions whose lines are not shown.
pub const ELSEWHERE: &str = "talks-elsewhere";
/// How high they get at most.
const HIGHEST: f32 = 256.0;
/// How many of those who said something in a settled one are seen.
const FACES: usize = 3;

/// The part of a settled discussion, which is hidden at first.
pub fn part(id: &str) -> String {
    format!("inline-{id}")
}

fn known<'a>(app: &'a App, id: &str) -> Option<&'a Discussion> {
    app.pulls.known()?.discussions.iter().find(|it| it.id == id)
}

/// What stands below a line. Settled ones are only the faces at the end of the line until they are wanted.
pub fn talk(app: &App, id: &str, look: &Look) -> El {
    let Some(it) = known(app, id) else { return col() };
    let shown = |it: &Discussion| app.pulls.desk.is_open(&part(&it.id), false);
    // All of a line are behind the same faces, which stand with the first.
    let all = app.pulls.known().into_iter().flat_map(|it| &it.discussions);
    let beside = all.filter(|of| (&of.path, of.line, of.removed) == (&it.path, it.line, it.removed));
    let first = beside.clone().next().is_some_and(|it| it.id == id);
    let settled: Vec<_> = beside.filter(|it| first && it.settled).collect();
    let open = settled.iter().all(|it| shown(it));
    col()
        .key(format!("inline-{id}"))
        .w_full()
        .children((!it.settled || shown(it)).then(|| card(app, it, look)))
        .children((!settled.is_empty()).then(|| faces(&settled, open, look)))
}

fn faces(settled: &[&Discussion], shown: bool, look: &Look) -> El {
    let mut authors: Vec<&str> = Vec::new();
    for said in settled.iter().flat_map(|it| &it.remarks) {
        if !authors.contains(&who(&said.author)) {
            authors.push(who(&said.author));
        }
    }
    let last = authors.len().min(FACES).saturating_sub(1);
    let faces = authors.into_iter().take(FACES).enumerate().map(|(at, login)| {
        let face = row().size(16.0, 16.0).center().child(self::face(look, login, 14.0));
        // The next one lies over it, with some room around.
        let face = if at < last { face.cutout_circle([20.0, 8.0], 7.5, 8.5) } else { face };
        face.key(login.to_owned()).ml(if at == 0 { 0.0 } else { -4.0 })
    });
    let parts: Vec<String> = settled.iter().map(|it| part(&it.id)).collect();
    let said = (look.texts.settled_talks)(settled.len());
    let button = row()
        .key("faces")
        .h(size::TARGET)
        .min_w(size::TARGET)
        .center()
        .radius(size::TARGET / 2.0)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(said.clone())
        .help(said)
        .expanded(shown)
        .focusable(true)
        .focus_ring(2.0, -2.0, look.focus)
        .children(faces)
        .on_press(move |app: &mut App| {
            for part in &parts {
                if app.pulls.desk.is_open(part, false) == shown {
                    app.pulls.desk.turn(part);
                }
            }
        });
    // It belongs to the line above.
    row().key("over").absolute(0.0, -size::TARGET + 2.0).w_full().pr(12.0).justify_end().child(button)
}

fn card(app: &App, it: &Discussion, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let muted = t.muted_foreground;
    let (glyph, color, state) = if it.settled {
        (&icons::CIRCLE_CHECK, t.success_foreground, texts.resolved)
    } else {
        (&icons::CIRCLE, muted, texts.discussion_open)
    };
    let fold = format!("inline-fold-{}", it.id);
    let open = app.pulls.desk.is_open(&fold, true);
    let said = format!("{state} · {}", (texts.discussion_size)(it.remarks.len()));
    let turn = row()
        .key("turn")
        .h(size::TARGET)
        .center_y()
        .radius(size::SMALL_RADIUS)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(said.clone())
        .expanded(open)
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .hover_group()
        .child(small(said, muted).group_color(t.foreground))
        .on_press(move |app: &mut App| app.pulls.desk.turn(&fold));
    let whole = it.clone();
    let quiet =
        |words, glyph| Button::new(words).glyph(glyph).sign_size(12.0).kind(Kind::Ghost).size(Size::Xs);
    let chat = it.remarks.first().and_then(|first| {
        to_chat(app, first, Some(it), quiet(texts.add_to_chat, &icons::MESSAGE_SQUARE_PLUS), look)
    });
    let head = row()
        .key("head")
        .w_full()
        .gap(8.0)
        .center_y()
        .child(icon(glyph, 14.0).color(color).a11y_hidden())
        .child(turn)
        .children(it.outdated.then(|| small(texts.discussion_outdated, muted).key("outdated")))
        .child(spacer())
        .child(fix(app, look, move |about| asks::thread(about, &whole)))
        .children(chat)
        .child(settle(app, it, look));
    let rest = open.then(|| {
        let said = it.remarks.iter().map(|it| remark(app, it, look));
        let answer = to_answer(app, it, look).map(|it| row().key("reply").w_full().mt(8.0).child(it));
        col()
            .key("rest")
            .w_full()
            .child(col().key("said").w_full().mt(8.0).gap(12.0).children(said))
            .children(answer)
            .children(self::answer(app, it, look).map(|it| it.mt(8.0)))
    });
    let card = col()
        .key("card")
        .w_full()
        .px(13.0)
        .py(if open { 13.0 } else { 5.0 })
        .radius(12.0)
        .border(1.0, t.border.alpha(t.border.a * 0.7))
        .fill(t.background)
        .child(head)
        .children(rest);
    col().key("around").w_full().px(12.0).py(8.0).child(card)
}

fn remark(app: &App, it: &Remark, look: &Look) -> El {
    let head = row().key("head").w_full().center_y().child(identity(app, it, look));
    let words = words::words(app, On::Pull, it, look);
    let words = words.map(|it| col().key("body").w_full().mt(4.0).child(it));
    col().key(format!("said-{}", it.id)).w_full().role("article").hover_group().child(head).children(words)
}

/// The discussions whose lines are not among the changes shown, behind one line.
pub fn elsewhere(app: &App, look: &Look, _: &mut Vec<El>) -> Option<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let files = &app.pulls.files;
    // The changes of one commit count their lines in another way.
    let whole = app.pulls.commit.is_none();
    files.totals().filter(|_| whole).or_else(|| app.pulls.commit_files.totals())?;
    let all = &app.pulls.known()?.discussions;
    let lost: Vec<_> = all.iter().filter(|it| !(whole && files.places(&it.id))).collect();
    if lost.is_empty() {
        return None;
    }
    let open = app.pulls.desk.is_open(ELSEWHERE, false);
    let arrow = if open { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT };
    let turn = row()
        .key("turn")
        .w_full()
        .h(32.0)
        .px(SIDE)
        .gap(6.0)
        .center_y()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(texts.talks_elsewhere)
        .expanded(open)
        .focusable(true)
        .focus_ring(2.0, -2.0, look.focus)
        .child(small(texts.talks_elsewhere, t.muted_foreground))
        .child(icon(arrow, 14.0).color(t.muted_foreground).a11y_hidden())
        .child(small(lost.len().to_string(), t.muted_foreground).key("count"))
        .on_press(|app: &mut App| app.pulls.desk.turn(ELSEWHERE));
    let list = open.then(|| {
        let mut path = "";
        let entries = lost.into_iter().map(|it| {
            let first = std::mem::replace(&mut path, &it.path) != it.path;
            let name = first.then(|| {
                let name = text(it.path.clone()).key("path").font(font::SMALL).color(t.muted_foreground);
                row().w_full().px(12.0).child(name.truncate().shrink())
            });
            let line = texts.discussion_line.replacen("{}", &it.line.to_string(), 1);
            let line = row().w_full().px(12.0).child(small(line, t.muted_foreground).key("line"));
            col()
                .key(format!("lost-{}", it.id))
                .w_full()
                .children(name)
                .child(line)
                .child(card(app, it, look))
        });
        col()
            .key("list")
            .w_full()
            .max_h(HIGHEST)
            .px(4.0)
            .pb(4.0)
            .gap(4.0)
            .scroll(ScrollSpec::default())
            .children(entries)
    });
    let edge = [0.0, 0.0, 1.0, 0.0];
    Some(col().key(ELSEWHERE).w_full().border_sides(edge, line(look)).child(turn).children(list))
}
