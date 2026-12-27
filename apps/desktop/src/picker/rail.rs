//! The favourites and the agents at the side of the window, one below the other.

use crucible_kit::Look;
use crucible_theme::{icons, size};
use rune::{Color, Cursor, El, FocusGroupAxis, IntoPressHandler, ScrollSpec, Tx, col, el, icon, row};

use super::window::faint;
use super::{Picker, Place, Wish, accounts_for, can_work, place_of};
use crate::app::App;
use crate::emblem::account_sign;
use crate::usage;

pub const WIDTH: f32 = 44.0;

pub fn key_of(place: &Place) -> String {
    match place {
        Place::Starred => "at-starred".into(),
        Place::Account(id) => format!("at-{id}"),
    }
}

pub fn rail(app: &App, picker: &Picker, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let place = |place: Place, label: String, sign: El, ready: bool| {
        let here = picker.place == place;
        let mark = el().key("mark").absolute(33.0, 8.0).size(3.0, 20.0).radius(1.5).fill(t.primary);
        let key = key_of(&place);
        let tile = tile(&key, &label, sign, look).checked(here).children(here.then_some(mark));
        if ready {
            press(tile, move |app: &mut App, tx: &mut Tx| app.go_to_place(place.clone(), tx))
        } else {
            tile.disabled(true).opacity(size::OFF)
        }
    };
    let star = icon(&icons::STAR_FILLED, 20.0).color(t.foreground).a11y_hidden();
    let all: Vec<_> = accounts_for(app, picker.wish).collect();
    let accounts = all.iter().filter(|it| it.expected(place_of(app, picker.wish))).map(|it| {
        let ready = can_work(app, picker.wish, it);
        let label = match (&it.problem, app.thread().filter(|_| picker.wish == Wish::Message)) {
            (Some(problem), _) => format!("{}: {problem}", it.name),
            (None, Some(_)) if !ready => texts.stays_with_agent.replace("{}", &it.name),
            (None, None) if !ready => {
                let with = it.same_as.as_ref().and_then(|id| all.iter().find(|it| it.id == *id));
                let with = with.map(|it| texts.same_login.replace("{}", &it.name)).unwrap_or_default();
                format!("{}\n{with}", it.name)
            }
            _ => it.name.clone(),
        };
        // How close it is to its limit, as far as it said.
        let label = app.tightest(&it.id).map_or(label.clone(), |limit| {
            let left = usage::percent(usage::left(&limit, (app.clock)()), texts);
            let left = texts.limit_left.replacen("{}", &left, 1);
            format!("{label}\n{left} ({})", usage::named(&limit, texts))
        });
        place(
            Place::Account(it.id.clone()),
            label,
            account_sign(app, it, t.popover.mix(t.muted, 0.3), look, 20.0),
            ready,
        )
    });
    let places = col()
        .key("places")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .padding(4.0)
        .gap(4.0)
        .scroll(ScrollSpec::default())
        .child(place(Place::Starred, texts.starred.into(), star, true))
        .child(el().key("line").w_full().h(1.0).fill(faint(t.border, 0.7)))
        .children(accounts);
    let plus = icon(&icons::PLUS, 20.0).color(t.muted_foreground).group_color(t.foreground).a11y_hidden();
    let add = press(tile("add", texts.add_provider, plus, look), |app: &mut App, tx: &mut Tx| {
        app.picker = None;
        app.choose_provider(tx);
    });
    col()
        .key("rail")
        .w(WIDTH)
        .h_full()
        .min_h(0.0)
        .fill(faint(t.muted, 0.3))
        .role("toolbar")
        .label(texts.providers)
        .focus_group()
        .focus_group_axis(FocusGroupAxis::Vertical)
        .focus_group_active(key_of(&picker.place))
        .child(places)
        // Those of another computer are added in its own window.
        .children(app.elsewhere().is_none().then(|| row().key("foot").padding(4.0).pt(0.0).child(add)))
}

fn tile(key: &str, label: &str, sign: El, look: &Look) -> El {
    let inside = row()
        .key("in")
        .size(36.0, 36.0)
        .center()
        .radius(6.0)
        .fill(Color::TRANSPARENT)
        .group_fill(look.theme.t.foreground.alpha(0.1))
        .child(sign);
    row()
        .key(key.to_owned())
        .size(36.0, 36.0)
        .radius(6.0)
        .role("button")
        .label(label.to_owned())
        .help(label.to_owned())
        .child(inside)
}

fn press<M>(tile: El, pressed: impl IntoPressHandler<M>) -> El {
    tile.hover_group().focusable(true).no_focus_ring().cursor(Cursor::Pointer).on_press(pressed)
}
