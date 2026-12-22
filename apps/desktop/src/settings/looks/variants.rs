//! The card of a collection: one ball for light and one for dark, and above the one that is pointed at a fan with all
//! that can be chosen for it. The measures are those of DevBench, see THIRD_PARTY_NOTICES.md.

use crucible_kit::Look;
use crucible_theme::font;
use rune::{Cursor, El, TextStyle, Transition, Tx, el, row, text};

use super::library::{acts, badge, foot, shell};
use super::preview::{BALL, Sample, ball, sample, shrunk};
use crate::app::App;
use crate::themes::{Choice, Own, lifted, variants};

/// From the middle of the card to that of a ball.
const APART: f32 = 52.0;
/// How far the first and the last of a fan are from each other, and how much lower they are than its middle.
const FAN: f32 = 68.0;
const BEND: f32 = 10.0;
/// One in it, and its ball as a part of a large one.
const ONE: f32 = 28.0;
const SHARE: f32 = 0.43;
const NAMES: f32 = 96.0;
/// The edge of the card is a part of this.
const TOP: f32 = 1.0;
const HIGH: f32 = 80.0 + TOP;

struct Variant {
    id: u32,
    /// What tells it from the others.
    name: String,
    sample: Sample,
    on: bool,
}

pub fn card(app: &App, look: &Look, group: &[&Own], wide: f32) -> El {
    let texts = look.texts;
    let shown = app.shown_of(group);
    let label = shown.theme.collection.as_ref().map_or("", |it| &it.label);
    let id = shown.theme.collection.as_ref().map_or("", |it| &it.id);
    let names: Vec<String> = group.iter().map(|it| it.called(texts)).collect();
    let short = variants(&names);
    let balls = [false, true].into_iter().flat_map(|dark| {
        let of = |(own, name): (&&Own, &String)| {
            let choice = Choice::Own(own.id);
            let sample = sample(app, choice, dark)?;
            Some(Variant { id: own.id, name: name.clone(), sample, on: app.theme_of(dark) == choice })
        };
        let all: Vec<Variant> = group.iter().zip(&short).filter_map(of).collect();
        let middle = wide / 2.0 + if dark { APART } else { -APART };
        half(app, look, id, dark, &all, middle)
    });
    let left = |app: &mut App, inside: bool, _: &mut Tx| {
        if !inside {
            app.close_variants(false);
        }
    };
    let mut balls = row()
        .key("balls")
        .w_full()
        .h(HIGH)
        .role("group")
        .label(texts.theme_variants)
        .on_hover_change(left)
        .on_focus_within_change(left)
        .children(balls);
    if let Some(dark) = [false, true].into_iter().find(|dark| app.themes.is_fanned(id, *dark)) {
        let opener = opener(id, dark);
        balls = balls.on_escape(move |app: &mut App, tx| {
            app.close_variants(true);
            tx.focus(opener.clone(), false);
        });
    }
    let name = shown.called(texts);
    let said = texts.use_collection.replacen("{}", label, 1).replacen("{}", &name, 1);
    let first = group[0].id;
    let key = format!("collection-{first}");
    shell(look, key, said, texts.first_variants)
        .child(balls)
        .child(foot(look, label, acts(look, Choice::Own(shown.id), Some(shown), &name, Some(label))))
        .on_press(move |app: &mut App| app.choose_collection(first))
}

/// The key of the ball that opens a fan.
fn opener(collection: &str, dark: bool) -> String {
    format!("{}-of-{collection}", if dark { "dark" } else { "light" })
}

/// The ball for light or dark with its name, and its fan if that is open.
fn half(app: &App, look: &Look, id: &str, dark: bool, all: &[Variant], middle: f32) -> Vec<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let Some(now) = all.iter().find(|it| it.on).or(all.first()) else { return Vec::new() };
    let said = match (all.len(), dark) {
        (1, false) => texts.use_light_variant.into(),
        (1, true) => texts.use_dark_variant.into(),
        (count, dark) => {
            let said = if dark { texts.choose_dark_variant } else { texts.choose_light_variant };
            said.replacen("{}", &count.to_string(), 1)
        }
    };
    let (chosen, fan) = (now.id, (id.to_owned(), dark));
    let focused = fan.clone();
    let mut round = row()
        .key(opener(id, dark))
        .absolute(middle - BALL / 2.0, TOP + 8.0)
        .size(BALL, BALL)
        .radius(BALL / 2.0)
        .role("radio")
        .label(said.replacen("{}", &now.name, 1))
        .checked(now.on)
        .help(format!("{}: {}", if dark { texts.dark } else { texts.light }, now.name))
        .focusable(true)
        .focus_ring(2.0, -5.0, look.focus)
        .cursor(Cursor::Pointer)
        .child(ball(look, now.sample, dark))
        .on_press(move |app: &mut App| app.choose_variant(chosen, dark))
        .on_hover_change(move |app: &mut App, inside, _| {
            if inside {
                app.point_at_variants(&fan);
            }
        })
        .on_focus_change(move |app: &mut App, inside, _| {
            if inside {
                app.focus_variants(&focused);
            }
        });
    if now.on {
        let ring = el().absolute(0.0, 0.0).size(BALL, BALL).radius(BALL / 2.0).border(2.0, t.ring);
        let sign = badge(look, dark, 10.0).absolute(BALL - 14.0, BALL - 14.0);
        round = round.child(ring.a11y_hidden()).child(sign);
    }
    let more = (all.len() > 1).then(|| {
        text(format!("+{}", all.len() - 1))
            .font(TextStyle::new(10.0, 500.0).lh(14.0))
            .color(t.muted_foreground)
            .px(4.0)
            .radius(7.0)
            .fill(t.muted)
    });
    let name = text(now.name.clone()).key("words").font(font::TINY_MEDIUM).color(t.foreground);
    let name = row()
        .key(if dark { "dark-name" } else { "light-name" })
        .absolute(middle - NAMES / 2.0, HIGH - 16.0)
        .size(NAMES, 16.0)
        .gap(4.0)
        .center()
        .child(name.truncate().shrink())
        .children(more)
        .a11y_hidden();
    let open = all.len() > 1 && app.themes.is_fanned(id, dark);
    let fan = all.iter().enumerate().filter(|_| open).map(|(at, it)| {
        let from_middle = at as f32 / (all.len() - 1) as f32 - 0.5;
        one(look, it, dark, at)
            .absolute(middle + from_middle * FAN - ONE / 2.0, TOP + 4.0 + from_middle.abs() * BEND)
    });
    [round, name].into_iter().chain(fan).collect()
}

/// One of a fan.
fn one(look: &Look, it: &Variant, dark: bool, at: usize) -> El {
    let (t, texts, id) = (&look.theme.t, look.texts, it.id);
    let said = if dark { texts.use_for_dark } else { texts.use_for_light }.replace("{}", &it.name);
    let (edge, line) = if it.on { (2.0, t.ring) } else { (1.0, t.border.alpha(t.border.a * 0.7)) };
    lifted(row())
        .key(format!("{}-{id}", if dark { "dark" } else { "light" }))
        .size(ONE, ONE)
        .radius(ONE / 2.0)
        .fill(t.background)
        .border(edge, line)
        .role("radio")
        .label(said.clone())
        .help(said)
        .checked(it.on)
        .focusable(true)
        .focus_ring(2.0, -2.0, look.focus)
        .cursor(Cursor::Pointer)
        .transition(Transition::scale(0.55).combined(Transition::opacity()))
        .enter_delay(at as f32 * 0.035)
        .child(shrunk(look, it.sample, dark, ONE, SHARE))
        .on_press(move |app: &mut App| app.choose_variant(id, dark))
}
