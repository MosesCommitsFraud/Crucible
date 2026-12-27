//! The search and the models it finds, or those of the agent chosen at the side.

use crucible_kit::{KeepsFocus, Look, keycaps};
use crucible_proto::{Account, Limit, Model};
use crucible_theme::{font, icons};
use rune::{Cursor, El, Mods, ScrollSpec, TextStyle, col, icon, row, spacer, text};
use rune_kit::TextInput;

use super::window::faint;
use super::{Picker, Place, SEARCH, Wish, is_chosen, line_key};
use crate::agents::models::is_starred;
use crate::app::App;
use crate::choice;
use crate::emblem::account_sign;
use crate::shortcuts::Shortcut;
use crate::usage;

/// Of a model in the list.
const HIGH: f32 = 32.0;

pub fn models(app: &App, picker: &Picker, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let searches = picker.searches();
    let field = TextInput::new(&picker.search)
        .label(texts.search_models.trim_end_matches('.'))
        .placeholder(texts.search_models)
        .on_edit(|app: &mut App| match &mut app.picker {
            Some(picker) => &mut picker.search,
            None => &mut app.list.search,
        })
        .on_key_preview(App::search_key);
    let found = app.listed();
    let nothing = found.is_empty().then(|| {
        let none = if picker.place == Place::Starred && !searches {
            texts.none_starred
        } else {
            texts.no_model_found
        };
        let none = text(none).font(font::UI).color(t.muted_foreground);
        row().key("nothing").w_full().padding(8.0).justify_center().child(none)
    });
    let count = found.len();
    // Asked for once for each agent, as it goes through all that was reported.
    let mut limits: Vec<(&str, Vec<Limit>)> = Vec::new();
    for (account, _) in &found {
        if limits.iter().all(|it| it.0 != account.id) {
            limits.push((&account.id, app.limits_of(&account.id)));
        }
    }
    let lines = found.into_iter().enumerate();
    let lines = lines.map(|(at, (account, model))| {
        let limits = limits.iter().find(|it| it.0 == account.id).map_or(&[][..], |it| &it.1);
        line(app, picker, (at, account, model), usage::limit_for(limits, &model.name), look)
    });
    let more = app.shows_more().map(|all| {
        let said = if all { texts.show_less } else { texts.more_models };
        let more = row()
            .key("more")
            .w_full()
            .h(28.0)
            .px(8.0)
            .center_y()
            .radius(4.0)
            .hover_group()
            .hover(t.foreground.alpha(0.09))
            .cursor(Cursor::Pointer)
            .role("button")
            .label(said)
            .expanded(all)
            .keeps_focus()
            .child(text(said).font(font::UI).color(t.muted_foreground).group_color(t.foreground))
            .on_press(App::toggle_all);
        if picker.search.focused && picker.at() == count { more.fill(t.foreground.alpha(0.09)) } else { more }
    });
    let list = col()
        .key("model-list")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(12.0)
        .pt(11.0)
        .pb(6.0)
        .gap(2.0)
        .role("listbox")
        .label(texts.model)
        .scroll(ScrollSpec::default())
        .children(nothing)
        .children(lines)
        .children(more);
    let line = if searches { 0.0 } else { 1.0 };
    col()
        .key("models")
        .w(0.0)
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .min_h(0.0)
        .fill(faint(t.muted, 0.4))
        .border_sides([0.0, 0.0, 0.0, line], faint(t.border, 0.7))
        .child(choice::search(field, SEARCH, picker.search.focused, look).px(12.0).pt(9.0))
        .child(list)
}

/// A model with what is left of its limit, its star and the keys that choose it.
fn line(
    app: &App,
    picker: &Picker,
    (at, account, model): (usize, &Account, &Model),
    limit: Option<&Limit>,
    look: &Look,
) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let pointed = picker.search.focused && picker.at() == at;
    let message = picker.wish == Wish::Message;
    let chosen = is_chosen(app, picker.wish, account, model) || message && app.gets_too(account, model);
    let starred = is_starred(app, account, model);
    let (glyph, ink, label) = if starred {
        (&icons::STAR_FILLED, t.warning, texts.unstar)
    } else {
        (&icons::STAR, t.muted_foreground, texts.star)
    };
    // In the list of favourites every star would only say the same.
    let always = starred && (picker.place != Place::Starred || picker.searches());
    let sign = icon(glyph, 12.0).color(ink).a11y_hidden();
    let of = (account.id.clone(), model.id.clone());
    // The one that is listed may be on another computer.
    let home = app.elsewhere().filter(|_| message).map(|it| it.address.clone());
    let star = row()
        .key("star")
        .size(24.0, 24.0)
        .center()
        .radius(8.0)
        .hover(look.theme.calm.rest)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{label}: {}", model.name))
        .help(label)
        .checked(starred)
        .keeps_focus()
        .child(if always || pointed { sign } else { sign.group_opacity(0.0, 1.0) })
        .on_press(move |app: &mut App| app.star(home.as_deref(), &of.0, &of.1));
    let keys = (at < 9 && message).then(|| app.shortcuts.keycaps(Shortcut::Take(at as u8 + 1), texts));
    let keys = keys.flatten().map(|it| row().key("keys").child(keycaps(look, &[it.join("+")])).a11y_hidden());
    let uses = app.settings.shows_used;
    let limit = limit.map(|it| {
        let (percent, tone) = usage::remaining(it, uses, (app.clock)(), look);
        let says = if uses { texts.limit_used } else { texts.limit_left };
        let says = format!("{} {}", usage::named(it, texts), says.replacen("{}", &percent, 1));
        let ink = tone.unwrap_or(t.muted_foreground);
        text(percent).key("limit").font(font::even(font::SMALL)).color(ink).label(says.clone()).help(says)
    });
    let name = TextStyle::new(14.0, 400.0).lh(19.25);
    let line = row()
        .key(line_key(at))
        .w_full()
        .h(HIGH)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(4.0)
        .hover_group()
        .hover(t.foreground.alpha(0.09))
        .cursor(Cursor::Pointer)
        .role("option")
        .label(format!("{}, {}", model.name, account.name))
        .a11y_selected(chosen)
        .keeps_focus()
        .child(account_sign(app, account, t.popover, look, 16.0))
        .child(text(model.name.clone()).key("name").font(name).color(t.foreground).truncate().shrink())
        .children(
            chosen.then(|| icon(&icons::CHECK, 14.0).key("chosen").color(t.muted_foreground).a11y_hidden()),
        )
        .child(spacer())
        .child(row().key("marks").gap(6.0).center_y().child(star).children(limit).children(keys))
        .on_press_with(Mods { shift: true, ..Mods::default() }, move |app: &mut App| app.toggle_other(at))
        .on_press(move |app: &mut App| app.take(at));
    if pointed { line.fill(t.foreground.alpha(0.09)) } else { line }
}
