//! What was put beside a pull request on its server, such as reports.

use crucible_kit::{Button, Kind, Look, Size, spinner};
use crucible_proto::{ArtifactBody, Failure, Pull, PullArtifact};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, ScrollSpec, TextStyle, Tx, col, icon, row, spacer, text};

use super::{SIDE, line, open_on, scrolls, small};
use crate::app::App;
use crate::desk::On;
use crate::desk::words::body;
use crate::reason;

const SOURCE: TextStyle = TextStyle::new(12.0, 400.0).mono().lh(19.5);
const HIGHEST: f32 = 320.0;

pub fn artifacts(app: &App, pull: &Pull, look: &Look) -> El {
    let (texts, seen) = (look.texts, &app.pulls.artifacts);
    let middle = |it: El| col().key("artifacts").w_full().grow(1.0).center().child(it);
    let found = match &seen.known {
        None => return middle(spinner(look, 16.0, look.theme.t.muted_foreground)),
        Some(Err(failure)) => return middle(failed(failure, look)),
        Some(Ok(found)) => found,
    };
    if found.all.is_empty() && seen.page == 0 {
        return middle(crucible_kit::empty(look, &icons::PACKAGE_OPEN, texts.artifacts_none, "", None));
    }
    let all = found.all.iter().map(|it| one(app, pull, it, look));
    let turn = |key: &'static str, words: &str, on: bool, page: u32| {
        let button = Button::new(words).kind(Kind::Outline).size(Size::Xs).enabled(on);
        button.build(look, move |app: &mut App| app.show_artifacts(page)).key(key)
    };
    let pages = (seen.page > 0 || found.more).then(|| {
        row()
            .key("pages")
            .w_full()
            .py(12.0)
            .child(turn("before", texts.page_before, seen.page > 0, seen.page.saturating_sub(1)))
            .child(spacer())
            .child(turn("next", texts.next, found.more, seen.page + 1))
    });
    let list = col().key("list").w_full().px(SIDE).pb(80.0).children(all).children(pages);
    scrolls("artifacts", [list])
}

fn failed(failure: &Failure, look: &Look) -> El {
    let retry = Button::new(look.texts.retry).glyph(&icons::REFRESH).sign_size(14.0).size(Size::Sm);
    let retry = retry.build(look, App::look_at_artifacts).key("retry");
    let said = reason::said(failure, look.texts);
    crucible_kit::empty(look, &icons::PACKAGE_OPEN, look.texts.artifacts_failed, &said, Some(retry))
}

fn one(app: &App, pull: &Pull, it: &PullArtifact, look: &Look) -> El {
    let t = &look.theme.t;
    let (number, muted) = (it.number, t.muted_foreground);
    let open = it.body.is_some() && app.pulls.artifacts.open == Some(number);
    let url = format!("{}/artifacts/{number}", pull.url);
    let html = matches!(it.body, Some(ArtifactBody::Html(_)));
    let sign = if html { &icons::CODE_XML } else { &icons::FILE_TEXT };
    let by = (!it.author.is_empty()).then(|| small(format!("@{}", it.author), muted).key("by").truncate());
    let commit = it.commit.get(..7).map(|it| text(it.to_owned()).key("commit").font(font::SMALL.mono()));
    let facts = row().key("facts").w_full().gap(8.0).center_y();
    let name = text(it.name.clone()).key("name").font(font::UI_MEDIUM).color(t.foreground).wrap_anywhere();
    let words = col()
        .key("words")
        .w(0.0)
        .grow(1.0)
        .child(name)
        .child(facts.children(by).children(commit.map(|it| it.color(muted))));
    let glyph = |it, size| icon(it, size).color(muted).a11y_hidden();
    let head = row()
        .key("head")
        .w_full()
        .gap(12.0)
        .px(8.0)
        .py(10.0)
        .center_y()
        .radius(size::SMALL_ROW_RADIUS)
        .hover(t.accent.alpha(t.accent.a * 0.5))
        .cursor(Cursor::Pointer)
        .label(it.name.clone())
        .focusable(true)
        .focus_ring(2.0, -2.0, look.focus)
        .child(glyph(sign, 16.0))
        .child(words);
    let (address, shut) = (url.clone(), it.body.is_none());
    let head = if shut {
        let out = move |_: &mut App, tx: &mut Tx| drop(tx.open_url(&address));
        head.role("link").child(glyph(&icons::EXTERNAL_LINK, 14.0)).on_press(out)
    } else {
        let arrow = if open { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT };
        let turn = move |app: &mut App| app.turn_artifact(number);
        head.role("button").expanded(open).child(glyph(arrow, 16.0)).on_press(turn)
    };
    let said = it.body.as_ref().filter(|_| open).map(|it| match it {
        ArtifactBody::Markdown(said) => {
            col().key("said").w_full().padding(8.0).child(body(app, On::Pull, "artifact", said, look))
        }
        ArtifactBody::Html(said) => source(said, look),
    });
    let there = open.then(|| {
        let words = open_on(&pull.url, look);
        row()
            .key("open")
            .gap(4.0)
            .padding(8.0)
            .center_y()
            .self_start()
            .hover_group()
            .cursor(Cursor::Pointer)
            .role("link")
            .label(words.clone())
            .radius(size::SMALL_RADIUS)
            .focusable(true)
            .focus_ring(2.0, -2.0, look.focus)
            .child(small(words, muted).group_color(t.foreground))
            .child(glyph(&icons::EXTERNAL_LINK, 14.0))
            .on_press(move |_: &mut App, tx: &mut Tx| drop(tx.open_url(&url)))
    });
    col()
        .key(format!("artifact-{number}"))
        .w_full()
        .py(4.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], line(look))
        .child(head)
        .children(said)
        .children(there)
}

/// A page is shown as it is written. Nothing of it runs here.
fn source(said: &str, look: &Look) -> El {
    let t = &look.theme.t;
    let kind = text("HTML").key("kind").font(font::SMALL.mono()).color(t.muted_foreground);
    let head = row()
        .key("top")
        .w_full()
        .h(40.0)
        .px(14.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border)
        .child(spacer())
        .child(kind);
    let words = text(said.to_owned()).key("text").font(SOURCE).color(t.foreground).selectable(true);
    let frame = col()
        .key("source")
        .w_full()
        .max_h(HIGHEST)
        .fill(t.muted.alpha(t.muted.a * 0.3))
        .role("group")
        .label("HTML")
        .scroll(ScrollSpec::default())
        .child(row().padding(12.0).child(words));
    let boxed = col()
        .key("html")
        .w_full()
        .radius(size::CONTROL_RADIUS)
        .clip_rounded(size::CONTROL_RADIUS)
        .border(1.0, t.border)
        .padding(1.0)
        .child(head)
        .child(frame);
    col().key("said").w_full().px(8.0).child(boxed)
}
