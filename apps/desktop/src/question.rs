//! A question of the agent, on the pill above the field its answer is written in.

use crucible_chat::prose;
use crucible_kit::{Button, KeepsFocus, Kind, Look, Size, keycaps};
use crucible_proto::{Answer, Choice, Question, RequestId};
use crucible_theme::{font, icons, size};
use rune::{Align, Cursor, El, Tx, col, el, icon, row, text};

use crate::app::App;
use crate::pill::stepper;
use crate::view::CHAT;

/// The highest the options get, also as a share of the window.
const HIGHEST: f32 = 384.0;
const SHARE: f32 = 0.4;
/// So many letters the options have at most to stand beside each other, two of them and three.
const SHORT: (usize, usize) = (30, 15);
/// The same for a question that needs no more than a narrow pill.
const NARROW: (usize, usize) = (94, 22);

/// Nothing is said about it but its name.
fn is_bare(it: &Choice) -> bool {
    it.description.is_empty() || it.description == it.label
}

/// Whether the options stand beside each other.
fn is_short(question: &Question) -> bool {
    let options = &question.options;
    let most = if options.len() == 2 { SHORT.0 } else { SHORT.1 };
    let fits = |it: &Choice| is_bare(it) && it.label.chars().count() <= most;
    !question.multiple && (1..=3).contains(&options.len()) && options.iter().all(fits)
}

/// Whether the one that is shown needs less room than others.
pub fn is_narrow(app: &App) -> bool {
    app.question().is_some_and(|(_, at, all)| {
        let few = |said: &str, most| said.chars().count() <= most;
        is_short(&all[at])
            && few(&all[at].text, NARROW.0)
            && all[at].options.iter().all(|it| few(&it.label, NARROW.1))
    })
}

/// The one that is shown, in a window this `high`.
pub fn panel(app: &App, look: &Look, high: f32) -> Option<El> {
    let (id, at, all) = app.question()?;
    let question = &all[at];
    let style = look.theme.markdown().text(look.theme.t.foreground.alpha(0.95));
    let words = prose(&app.chat, look, CHAT, &format!("question-{id}-{at}"), &question.text);
    let words = words.style(style).hard_breaks(true).build(&look.theme.kit);
    let words = row()
        .key("words")
        .w_full()
        .pl(8.0)
        .pt(4.0)
        .pb(2.0)
        .gap(4.0)
        .items_start()
        .child(col().grow(1.0).w(0.0).min_w(0.0).child(words))
        .child(ways(look, id, (at, all.len())));
    // With the cursor in the field a number alone is a part of the answer.
    let writing = app.draft().focused;
    let own = !app.draft().text.trim().is_empty();
    let short = is_short(question);
    let options = question.options.iter().enumerate().map(|(place, it)| {
        let on = !own && app.chat.chosen(id, at).contains(&it.label);
        let keys = (place < 9).then(|| keys_of(place, writing));
        if short {
            short_one(look, it, place, on, keys)
        } else {
            option(look, it, place, on, question.multiple, keys)
        }
    });
    let options_of = if short { row().gap(4.0).items_stretch() } else { col().gap(2.0) };
    let options =
        options_of.key("options").w_full().role("group").label(question.text.clone()).children(options);
    let body = col().w_full().px(10.0).pt(6.0).pb(8.0).gap(4.0).child(words).child(options);
    Some(col().key(format!("question-{at}")).w_full().max_h(HIGHEST.min(high * SHARE)).child(body))
}

/// The way to the others, if there are any, and the one out of it.
fn ways(look: &Look, id: RequestId, (at, count): (usize, usize)) -> El {
    let texts = look.texts;
    let steps = (count > 1).then(|| {
        stepper(look, (at, count), false, [texts.previous_question, texts.next_question], App::skip_question)
    });
    let deny = Answer::Deny { reason: String::new() };
    let dismiss = Button::sign(&icons::X, texts.dismiss_question)
        .kind(Kind::GhostMuted)
        .size(Size::Xs)
        .build(look, move |app: &mut App| app.answer(id, deny.clone()));
    row().key("ways").gap(2.0).center_y().children(steps).child(dismiss.key("dismiss").keeps_focus())
}

/// What chooses the option at this place.
fn keys_of(place: usize, writing: bool) -> String {
    let number = place + 1;
    match (writing, cfg!(target_os = "macos")) {
        (false, _) => number.to_string(),
        (true, true) => format!("⌥{number}"),
        (true, false) => format!("Alt+{number}"),
    }
}

fn pressed(it: El, label: &str, place: usize, (role, on): (&'static str, bool)) -> El {
    it.key(label.to_owned())
        .cursor(Cursor::Pointer)
        .role(role)
        .checked(on)
        .label(label.to_owned())
        .keeps_focus()
        .on_press(move |app: &mut App, tx: &mut Tx| {
            app.choose(place, tx);
        })
}

/// One of a few that stand beside each other, all as wide.
fn short_one(look: &Look, option: &Choice, place: usize, on: bool, keys: Option<String>) -> El {
    let t = &look.theme.t;
    let edge = t.foreground.alpha(0.19);
    let ink = if on { t.foreground } else { t.foreground.alpha(0.75) };
    let said = text(option.label.clone()).font(font::TINY_MEDIUM).color(ink).wrap().wrap_anywhere();
    let face = row()
        .grow(1.0)
        .w(0.0)
        .min_h(27.0)
        .padding(4.0)
        .center()
        .radius(size::CONTROL_RADIUS)
        .fill(t.foreground.alpha(0.07))
        .border(1.0, if on { edge } else { edge.alpha(0.0) })
        .hover_border(edge)
        .focus_ring(2.0, 0.0, look.focus)
        .child(said.align(Align::Center).shrink());
    let face = pressed(face, &option.label, place, ("radio", on));
    match keys {
        Some(keys) => face.help(keys),
        None => face,
    }
}

fn option(look: &Look, option: &Choice, place: usize, on: bool, multiple: bool, keys: Option<String>) -> El {
    let t = &look.theme.t;
    let ink = if on { t.foreground } else { t.foreground.alpha(0.75) };
    let described = (!is_bare(option)).then_some(&option.description);
    let words = col()
        .key("words")
        .grow(1.0)
        .min_w(0.0)
        .shrink()
        .gap(2.0)
        .child(text(option.label.clone()).font(font::LINE).color(ink).wrap())
        .children(described.map(|it| text(it.clone()).font(font::SMALL).color(t.secondary_label).wrap()));
    let line = |it: El| row().h(18.0).center_y().child(it);
    let face = row().w_full().px(8.0).py(6.0).gap(10.0).items_start().radius(size::CONTROL_RADIUS);
    // The whole line says which one it is, as the mark is quiet.
    let face = if on { face.fill(t.foreground.alpha(0.065)) } else { face.hover(t.foreground.alpha(0.04)) };
    pressed(face, &option.label, place, (if multiple { "checkbox" } else { "radio" }, on))
        .child(line(mark(look, on, multiple)))
        .child(words)
        .children(keys.map(|it| line(keycaps(look, &[it])).key("number").mr(-4.0)))
}

/// A ring with a dot, or a box with a tick, in the colour of the text.
fn mark(look: &Look, on: bool, multiple: bool) -> El {
    let t = &look.theme.t;
    let ink = t.foreground;
    let face =
        row().key("mark").size(size::ICON, size::ICON).center().radius(if multiple { 4.0 } else { 8.0 });
    match (on, multiple) {
        (false, _) => face.border(1.0, ink.alpha(0.45)),
        (true, true) => face.fill(ink).child(icon(&icons::CHECK, 12.0).color(t.background).a11y_hidden()),
        (true, false) => face.border(1.0, ink).child(el().size(8.0, 8.0).radius(4.0).fill(ink)),
    }
}
