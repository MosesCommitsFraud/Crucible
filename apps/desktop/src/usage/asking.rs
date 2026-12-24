//! Asks once whether an agent's own records may be read, to count what ran without Crucible. The settings of the agent
//! have a switch for it from then on.

use crucible_kit::{Button, Kind, Look};
use crucible_proto::Account;
use crucible_theme::{font, size};
use rune::{El, col, row, text};
use rune_kit::{ControlSize, Switch};

use super::{Computer, Home};
use crate::app::App;
use crate::emblem;
use crate::settings::{group, line};

const WIDE: f32 = 384.0;

/// Every agent on the computers that are shown whose records nobody has allowed or forbidden to read.
fn asked<'a>(places: &'a [Computer<'a>]) -> Vec<(&'a Computer<'a>, Vec<&'a Account>)> {
    let undecided = places.iter().map(|place| {
        let of = place.counted.into_iter().flat_map(|it| it.undecided());
        (place, of.filter_map(|it| place.account(&it.account)).collect::<Vec<_>>())
    });
    undecided.filter(|it| !it.1.is_empty()).collect()
}

pub fn question(app: &App, look: &Look) -> Option<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let places: Vec<_> = app.shown_places().collect();
    let asked = asked(&places);
    if asked.is_empty() {
        return None;
    }
    let all: Vec<(Home, String)> = asked
        .iter()
        .flat_map(|(place, accounts)| accounts.iter().map(|it| (place.home(), it.id.clone())))
        .collect();
    let denied = &app.spending.denied;
    let reading = asked.iter().any(|it| it.0.counted.is_some_and(|it| it.reading));
    let groups = asked.iter().enumerate().map(|(at, (place, accounts))| {
        let rows = accounts
            .iter()
            .map(|it| row_of(it, place.home(), !denied.contains(&(place.home(), it.id.clone())), look));
        let name = (asked.len() > 1).then(|| {
            text(place.name(texts).to_owned()).font(font::SMALL_MEDIUM).color(t.muted_foreground).px(4.0)
        });
        let rows = group(look, "agents", None, rows.collect()).pb(0.0);
        col().key(format!("computer-{at}")).w_full().gap(8.0).children(name).child(rows)
    });
    let none = all.iter().all(|it| denied.contains(it));
    let answer = |allow: bool| {
        let all = all.clone();
        move |app: &mut App| {
            for of in &all {
                let allowed = allow && !app.spending.denied.contains(of);
                app.allow_records(of.0.as_deref(), &of.1, allowed);
            }
        }
    };
    let buttons = row()
        .key("answer")
        .w_full()
        .gap(8.0)
        .justify_end()
        .child(Button::new(texts.dont_allow).enabled(!reading).build(look, answer(false)).key("deny"))
        .child(
            Button::new(texts.allow)
                .kind(Kind::Main)
                .enabled(!reading && !none)
                .build(look, answer(true))
                .key("allow"),
        );
    let head = col()
        .key("about")
        .w_full()
        .gap(4.0)
        .child(text(texts.elsewhere_ask).font(font::HEADLINE).color(t.foreground).wrap())
        .child(text(texts.elsewhere_detail).font(font::UI).color(t.muted_foreground).wrap());
    let question = col()
        .key("question")
        .w(WIDE)
        .max_w_full()
        .min_h(544.0)
        .gap(20.0)
        .justify_center()
        .child(head)
        .child(col().key("groups").w_full().gap(16.0).children(groups))
        .child(buttons);
    Some(row().key("asking").w_full().justify_center().child(question))
}

fn row_of(account: &Account, home: Home, allowed: bool, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let of = (home, account.id.clone());
    let switch = Switch::new(allowed)
        .key("choice")
        .label(account.name.clone())
        .hide_label()
        .control_size(ControlSize::Regular)
        .on_toggle(move |app: &mut App| {
            if !app.spending.denied.remove(&of) {
                app.spending.denied.insert(of.clone());
            }
        })
        .build(&look.theme.kit)
        .min_h(size::TARGET);
    let words = col()
        .key("words")
        .w(0.0)
        .grow(1.0)
        .gap(2.0)
        .child(text(account.name.clone()).font(font::UI_MEDIUM).color(t.foreground).truncate())
        .child(text(texts.reads_history).font(font::SMALL).color(t.muted_foreground).wrap());
    row()
        .key(format!("of-{}", account.id))
        .w_full()
        .px(14.0)
        .py(12.0)
        .gap(12.0)
        .center_y()
        .child(row().size(20.0, 20.0).center().child(emblem::agent(&account.provider, look, 20.0)))
        .child(words)
        .child(switch)
}

/// The line among the settings of an agent that allows or forbids it. Nothing where it has no records of its own.
pub fn access(app: &App, account: &Account, look: &Look) -> Option<El> {
    let texts = look.texts;
    let here = &app.spending.here;
    let records = here.elsewhere.iter().flat_map(|it| &it.records).find(|it| it.account == account.id)?;
    let (allowed, id) = (records.allowed == Some(true), account.id.clone());
    let switch = Switch::new(allowed)
        .key("choice")
        .label(texts.usage_access)
        .hide_label()
        .control_size(ControlSize::Regular)
        .on_toggle(move |app: &mut App| app.allow_records(None, &id, !allowed))
        .build(&look.theme.kit)
        .min_h(size::TARGET);
    Some(line(look, texts.usage_access, Some(texts.reads_history)).key("usage-access").child(switch))
}
