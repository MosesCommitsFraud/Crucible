//! The settings of [`super::balance`]: whether new threads are spread over the computers, and how gladly each is taken.
//! Few look at them often, so they are folded, and what differs from the usual is said beside the name.

use std::f32::consts::FRAC_PI_2;

use crucible_kit::{Look, Texts};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, col, icon, row, text};
use rune_kit::{ControlSize, Switch};

use super::balance::Liking;
use super::row::way;
use crate::app::App;
use crate::handing::Home;
use crate::settings::{List, card, panel};

fn named(share: Liking, texts: &Texts) -> &'static str {
    match share {
        Liking::Prefer => texts.share_prefer,
        Liking::Normal => texts.share_normal,
        Liking::Less => texts.share_less,
        Liking::Never => texts.share_never,
    }
}

/// What differs from the usual, such as `builder prefer · laptop manual only`.
fn summary(app: &App, homes: &[Home], texts: &Texts) -> String {
    if !app.environments.kept.balanced {
        return texts.balance_off.to_owned();
    }
    let said = homes.iter().filter_map(|it| {
        let words = match app.share_of(it) {
            Liking::Normal => return None,
            Liking::Prefer => texts.prefers,
            Liking::Less => texts.takes_less,
            Liking::Never => texts.takes_never,
        };
        Some(words.replacen("{}", &app.name_of(it), 1))
    });
    said.collect::<Vec<_>>().join(" · ")
}

/// Nothing while there is only one computer.
pub fn group(app: &App, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let homes = app.homes();
    if homes.len() < 2 {
        return None;
    }
    let (open, on) = (app.environments.shares, app.environments.kept.balanced);
    let arrow = icon(&icons::CHEVRON_RIGHT, 16.0).key("arrow").color(t.muted_foreground).a11y_hidden();
    let arrow = if open { arrow.rotate(FRAC_PI_2) } else { arrow };
    let summary = summary(app, &homes, texts);
    let opener = row()
        .key("open")
        .w(0.0)
        .grow(1.0)
        .min_h(44.0)
        .py(8.0)
        .gap(8.0)
        .center_y()
        .radius(6.0)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(texts.balance)
        .description(summary.clone())
        .expanded(open)
        .focusable(true)
        .focus_ring(2.0, -2.0, look.focus)
        .on_press(|app: &mut App| app.environments.shares = !app.environments.shares)
        .child(arrow)
        .child(text(texts.balance).key("title").font(font::UI_MEDIUM).color(t.foreground))
        .child(text(summary).key("summary").font(font::SMALL).color(t.muted_foreground).truncate().shrink());
    let switch = Switch::new(on)
        .key("switch")
        .label(texts.balance_switch)
        .hide_label()
        .control_size(ControlSize::Small)
        .on_toggle(move |app: &mut App| app.environments.kept.balanced = !on)
        .build(&look.theme.kit)
        .min_h(size::TARGET)
        .center_y();
    let head = row().key("head").w_full().px(16.0).gap(16.0).center_y().child(opener).child(switch);
    let mut rows = vec![head];
    if open {
        let why = text(texts.balance_detail).key("why").font(font::SMALL).color(t.muted_foreground).wrap();
        rows.push(row().key("about").w_full().px(16.0).py(10.0).child(why.w_full()));
        rows.extend(homes.iter().map(|it| line(app, it, on, look, layer)));
    }
    let rows = if open { card(look, rows) } else { panel(look).children(rows) };
    Some(col().key("balance").w_full().pb(32.0).child(rows))
}

fn line(app: &App, home: &Home, on: bool, look: &Look, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let name = app.name_of(home);
    let place = home.as_deref().map_or("this".to_owned(), |it| it.replace('/', "-"));
    let of = home.clone();
    let choice = List {
        key: format!("share-{place}").into(),
        name: &texts.balance_preference.replacen("{}", &name, 1),
        choices: &Liking::ALL.map(|it| named(it, texts)),
        chosen: Liking::ALL.iter().position(|it| *it == app.share_of(home)),
        wide: 128.0,
        picture: None,
    };
    let choice = choice.build(app, look, layer, move |app, at, _| app.choose_share(&of, Liking::ALL[at]));
    let choice = if on { choice } else { row().key("off").opacity(0.5).inert().child(choice) };
    let words = col()
        .key("words")
        .w(0.0)
        .grow(1.0)
        .child(text(name).key("name").font(font::UI_MEDIUM).color(t.foreground).truncate())
        .child(text(way(home, texts)).key("way").font(font::SMALL).color(t.muted_foreground).truncate());
    row()
        .key(format!("environment-{place}"))
        .w_full()
        .px(16.0)
        .py(10.0)
        .gap(12.0)
        .center_y()
        .child(icon(app.picture_of(home), 16.0).key("sign").color(t.muted_foreground).a11y_hidden())
        .child(words)
        .child(choice)
}
