//! A question of the agent, above the field its answer is written in.

use crucible_chat::prose;
use crucible_kit::{Button, KeepsFocus, Kind, Look, Size, keycaps};
use crucible_proto::{Answer, Choice, Question};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, ScrollSpec, Tx, col, el, icon, row, spacer, text};

use crate::app::App;
use crate::view::CHAT;

/// The highest the options get, also as a share of the window.
const HIGHEST: f32 = 384.0;
const SHARE: f32 = 0.4;

/// The one that is shown, in a window this `high`.
pub fn panel(app: &App, look: &Look, high: f32) -> Option<El> {
    let (id, at, all) = app.question()?;
    let question = &all[at];
    let folded = app.chat.is_question_folded(id);
    let card = col().key(format!("question-{at}")).w_full().child(head(app, look, question, (at, all.len())));
    if folded {
        return Some(card);
    }
    let words = prose(&app.chat, look, CHAT, &format!("question-{id}-{at}"), &question.text);
    let words = words.hard_breaks(true).build(&look.theme.kit);
    // With the cursor in the field a number alone is a part of the answer.
    let writing = app.draft().focused;
    let own = !app.draft().text.trim().is_empty();
    let options = question.options.iter().enumerate().map(|(place, it)| {
        let on = !own && app.chat.chosen(id, at).contains(&it.label);
        option(look, it, place, on, question.multiple, writing)
    });
    let body = col()
        .w_full()
        .pl(16.0)
        .pr(16.0)
        .pb(4.0)
        .gap(6.0)
        .child(row().key("words").w_full().px(6.0).pt(2.0).child(words))
        .child(col().key("options").w_full().role("group").label(question.text.clone()).children(options));
    let body =
        col().key("body").w_full().max_h(HIGHEST.min(high * SHARE)).scroll(ScrollSpec::default()).child(body);
    Some(card.child(body))
}

/// What it is about and which one of how many it is. A press folds the options away.
fn head(app: &App, look: &Look, question: &Question, (at, asked): (usize, usize)) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let Some((id, ..)) = app.question() else { return row() };
    let folded = app.chat.is_question_folded(id);
    let says = if folded { texts.show_question } else { texts.hide_question };
    let about = |it: &str, color| text(it.to_owned()).font(font::SMALL).color(color).truncate().shrink();
    let sign = if folded { &icons::CHEVRON_UP } else { &icons::CHEVRON_DOWN };
    let toggle = row()
        .key("toggle")
        .grow(1.0)
        .min_w(0.0)
        .h(36.0)
        .pl(22.0)
        .pr(5.0)
        .gap(6.0)
        .center_y()
        .radius(12.0)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(says)
        .help(says)
        .expanded(!folded)
        .focusable(true)
        .keeps_focus()
        .on_press(move |app: &mut App| app.chat.fold_question(id))
        .child(about(&question.header, t.muted_foreground).key("about"))
        .children(folded.then(|| about(&question.text, t.secondary_label).key("asks")))
        .child(spacer())
        .children((asked > 1).then(|| {
            text(format!("{}/{asked}", at + 1))
                .key("count")
                .font(font::SMALL_MEDIUM)
                .color(t.muted_foreground)
        }))
        .child(icon(sign, 14.0).key("sign").color(t.muted_foreground).a11y_hidden());
    let deny = Answer::Deny { reason: String::new() };
    let dismiss = Button::sign(&icons::X, texts.dismiss_question)
        .kind(Kind::GhostMuted)
        .size(Size::Xs)
        .build(look, move |app: &mut App| app.answer(id, deny.clone()));
    row().key("head").w_full().pr(11.0).center_y().child(toggle).child(dismiss.key("dismiss"))
}

fn option(look: &Look, option: &Choice, place: usize, on: bool, multiple: bool, writing: bool) -> El {
    let t = &look.theme.t;
    let ink = if on { t.foreground } else { t.foreground.alpha(0.7) };
    let described = Some(&option.description).filter(|it| !it.is_empty() && **it != option.label);
    let words = col()
        .key("words")
        .grow(1.0)
        .min_w(0.0)
        .shrink()
        .gap(2.0)
        .child(text(option.label.clone()).font(font::UI_MEDIUM).color(ink).wrap())
        .children(described.map(|it| text(it.clone()).font(font::TINY).color(t.secondary_label).wrap()));
    let number = (place + 1).to_string();
    let number = match (writing, cfg!(target_os = "macos")) {
        (false, _) => number,
        (true, true) => format!("⌥{number}"),
        (true, false) => format!("Alt+{number}"),
    };
    let line = |it: El| row().h(20.0).center_y().child(it);
    row()
        .key(option.label.clone())
        .w_full()
        .px(6.0)
        .py(6.0)
        .gap(10.0)
        .items_start()
        .radius(6.0)
        .hover(t.muted.alpha(t.muted.a * 0.3))
        .cursor(Cursor::Pointer)
        .role(if multiple { "checkbox" } else { "radio" })
        .checked(on)
        .label(option.label.clone())
        .focusable(true)
        .keeps_focus()
        .on_press(move |app: &mut App, tx: &mut Tx| {
            app.choose(place, tx);
        })
        .child(line(mark(look, on, multiple)))
        .child(words)
        .children((place < 9).then(|| line(keycaps(look, &[number])).key("number").mr(-6.0)))
}

/// A ring with a dot, or a box with a tick.
fn mark(look: &Look, on: bool, multiple: bool) -> El {
    let t = &look.theme.t;
    let face =
        row().key("mark").size(size::ICON, size::ICON).center().radius(if multiple { 4.0 } else { 8.0 });
    if !on {
        let fill = if look.theme.dark { t.input.alpha(t.input.a * 0.32) } else { t.background };
        return face.fill(fill).border(1.0, t.foreground.alpha(0.55));
    }
    face.fill(t.primary).child(if multiple {
        icon(&icons::CHECK, 12.0).color(t.primary_foreground).a11y_hidden()
    } else {
        el().size(6.0, 6.0).radius(3.0).fill(t.primary_foreground)
    })
}
