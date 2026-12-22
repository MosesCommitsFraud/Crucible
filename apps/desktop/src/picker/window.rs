//! The button that says which model gets the message, and the window it opens.

use crucible_kit::{Look, Texts, well};
use crucible_proto::Extra;
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, FocusGroupAxis, Tx, col, icon, row, spacer, text};
use rune_kit::{Placement, Popover};

use super::options::{Group, bars, reasoning, speeds};
use super::{Picker, Wish, column, current, models, picked, rail, short_name, strength};
use crate::app::App;
use crate::composer::control;
use crate::emblem::account_sign;
use crate::modes;

/// Of the agents and their models. What the model can be told is beside them.
const MODELS: f32 = 360.0;
/// It stays the same whatever is listed. More than that scrolls.
const HEIGHT: f32 = 346.0;
/// Of the one in the settings, with its border.
const SMALL_HEIGHT: f32 = 301.0;
/// So many models are named on the button, and the signs of one more.
const NAMED: usize = 2;

/// A color of the theme with less of it.
pub fn faint(color: Color, share: f32) -> Color {
    color.alpha(color.a * share)
}

/// The button that opens the window, saying which model is chosen and how hard it thinks. Without room for the
/// word, the effort is a sign.
pub fn picker(app: &App, look: &Look, worded: bool, layer: &mut Vec<El>) -> Option<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let model = current(app)?;
    let shown = app.picker.as_ref().filter(|it| it.wish == Wish::Message);
    let open = shown.is_some();
    let group = reasoning(app).filter(|it| it.extra.is_none());
    let level = group.as_ref().map_or(0, |it| it.chosen(&app.setup()));
    // Left to the agent, there is nothing to say about it.
    let effort = group
        .as_ref()
        .filter(|_| level > 0)
        .map(|it| it.name(current(app), it.choices[level].as_deref(), texts));
    let bars = group.as_ref().and_then(|it| bars(&it.choices, level));
    let said = effort.as_ref().map(|it| {
        // A word space after the name, less than the gap between the parts of a button.
        let ink = if open { t.foreground } else { t.muted_foreground };
        // The highest are above the scale, so they keep their names.
        let named = bars.is_none_or(|it| it.0 > it.1) || !app.settings.effort_bars;
        if worded && named {
            text(it.clone()).key("effort").font(font::UI_MEDIUM).color(ink).ml(-2.0)
        } else {
            let (level, most) = bars.unwrap_or((level, group.as_ref().map_or(0, |it| it.choices.len() - 1)));
            strength(level.min(most), most, ink).key("effort-sign").ml(-2.0)
        }
    });
    let mut label = effort.map(|it| format!(", {}: {it}", texts.effort)).unwrap_or_default();
    // The others show in the window. A faster one costs more, so it is always in sight.
    let speed = app.setup().extras.get(&Extra::Speed).filter(|it| *it != "default").cloned();
    if let Some((speed, group)) = speed.as_ref().zip(speeds(app)) {
        label.push_str(&format!(", {}: {}", texts.extra_speed, group.name(current(app), Some(speed), texts)));
    }
    let speed = speed.map(|_| icon(&icons::BOLT, 12.0).key("speed").color(t.muted_foreground).a11y_hidden());
    let others = app.others();
    let names = std::iter::once(model).chain(others.iter().filter_map(|(account, setup)| {
        account.models.iter().find(|it| Some(&it.id) == setup.model.as_ref())
    }));
    let names: Vec<&str> = names.map(|it| short_name(&it.name)).collect();
    let accounts = app.account().into_iter().chain(others.iter().map(|it| it.0)).take(NAMED + 1);
    let signs = accounts.enumerate().map(|(at, it)| {
        // They lie on each other like cards.
        account_sign(app, it, t.background, look, 16.0).key(format!("agent-{at}")).ml(if at == 0 {
            0.0
        } else {
            -4.0
        })
    });
    let trigger = control(look)
        .label(format!("{}: {}{label}", texts.model, names.join(", ")))
        .expanded(open)
        .child(row().key("signs").children(signs))
        .child(
            text(named(&names, texts))
                .key("model")
                .font(font::UI_MEDIUM)
                .color(if open { t.foreground } else { t.foreground.alpha(0.8) })
                .truncate()
                .shrink(),
        )
        .children(said)
        .children(speed)
        .on_press(move |app: &mut App, tx: &mut Tx| if open { app.close_picker() } else { app.pick(tx) });
    let trigger = if open { trigger.fill(t.accent) } else { trigger };
    let mut popover = Popover::new("picker")
        .trigger(trigger)
        .label(texts.choose_model)
        .open(open)
        .placement(Placement::TopEnd)
        .boundary(crate::view::BELOW_BAR)
        .padding(0.0)
        .width(MODELS + column::WIDTH + 2.0)
        .on_key(App::picker_key)
        .on_close(App::close_picker);
    // What opens from the window lies above it.
    let mut above = Vec::new();
    if let Some(picker) = shown {
        popover = popover.child(body(app, picker, look, &mut above));
    }
    let trigger = popover.build(&look.theme.kit, layer);
    layer.extend(above);
    Some(trigger)
}

/// The same window for something in the settings, with only the models. `none` is said where nothing is chosen.
pub fn model_field(
    app: &App,
    wish: Wish,
    (key, label): (&'static str, &str),
    none: Option<&str>,
    look: &Look,
    layer: &mut Vec<El>,
) -> Option<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let (account, model) = picked(app, wish)?;
    let shown = app.picker.as_ref().filter(|it| it.wish == wish);
    let open = shown.is_some();
    let said = none.unwrap_or_else(|| short_name(&model.name));
    let sign = none.is_none().then(|| account_sign(app, account, t.background, look, 16.0).key("agent"));
    let face = well(look)
        .key(key)
        .h(28.0)
        .px(9.0)
        .gap(6.0)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{label}: {said}"))
        .expanded(open)
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .children(sign)
        .child(text(said.to_owned()).key("model").font(font::UI).color(t.foreground).truncate().shrink())
        .on_press(
            move |app: &mut App, tx: &mut Tx| {
                if open { app.close_picker() } else { app.pick_for(wish, tx) }
            },
        );
    let face = if open { face } else { face.hover(t.accent) };
    let mut popover = Popover::new(format!("{key}-models"))
        .trigger(face)
        .label(texts.choose_model)
        .open(open)
        .placement(Placement::BottomEnd)
        .padding(1.0)
        .width(MODELS + 2.0)
        .on_key(App::picker_key)
        .on_close(App::close_picker);
    if let Some(picker) = shown {
        popover = popover.child(agents(app, picker, look).h(SMALL_HEIGHT - 2.0).shrink());
    }
    Some(popover.build(&look.theme.kit, layer))
}

fn named(names: &[&str], texts: &Texts) -> String {
    let said = names[..names.len().min(NAMED)].join(", ");
    match names.len().saturating_sub(NAMED) {
        0 => said,
        more => texts.models_more.replacen("{}", &said, 1).replace("{}", &more.to_string()),
    }
}

/// Who there is, and beside it the models.
fn agents(app: &App, picker: &Picker, look: &Look) -> El {
    row()
        .key("agents")
        .w(MODELS)
        .min_h(0.0)
        .children((!picker.searches()).then(|| rail::rail(app, picker, look)))
        .child(models::models(app, picker, look))
}

fn body(app: &App, picker: &Picker, look: &Look, layer: &mut Vec<El>) -> El {
    let models = agents(app, picker, look).h_full();
    let choices = row()
        .key("body")
        .w_full()
        .h(HEIGHT)
        // A low window leaves less room than that.
        .min_h(0.0)
        .shrink()
        .child(models)
        .child(column::column(app, look, layer));
    // The line around the window lies on what is in it.
    col().w_full().min_h(0.0).shrink().padding(1.0).child(choices).child(foot(app, look, layer))
}

/// How fast the model answers and what the agent may do without asking.
fn foot(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let t = &look.theme.t;
    row()
        .key("foot")
        .w_full()
        .h(45.0)
        .px(12.0)
        .center_y()
        .gap(8.0)
        .fill(faint(t.muted, 0.4))
        .border_sides([1.0, 0.0, 0.0, 0.0], faint(t.border, 0.7))
        .children(speeds(app).map(|it| speed(app, it, look)))
        .child(spacer())
        .child(modes::in_picker(app, look, layer))
}

fn speed(app: &App, group: Group, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let chosen = group.chosen(&app.setup());
    let last = group.choices.len().saturating_sub(1);
    let round = |here: bool| if here { 6.0 } else { 0.0 };
    let (extra, title) = (group.extra, group.title(texts));
    let parts = group.choices.iter().cloned().enumerate().map(|(at, id)| {
        let on = at == chosen;
        let name = group.name(current(app), id.as_deref(), texts);
        let ink = if on { t.foreground } else { t.muted_foreground };
        let fast =
            (at > 0).then(|| icon(&icons::BOLT, 12.0).color(ink).group_color(t.foreground).a11y_hidden());
        row()
            .key(group.line_key(id.as_ref()))
            .h(size::TARGET)
            .px(8.0)
            .gap(4.0)
            .center()
            .clip_corners([round(at == 0), round(at == last), round(at == last), round(at == 0)])
            .fill(if on { faint(t.input, 0.72) } else { Color::TRANSPARENT })
            .hover_group()
            .role("radio")
            .label(name.clone())
            .checked(on)
            .focusable(true)
            .focus_ring(2.0, -2.0, t.ring)
            .cursor(Cursor::Pointer)
            .children(fast)
            .child(text(name).font(font::SMALL).color(ink).group_color(t.foreground))
            .on_press(move |app: &mut App| app.choose_in(extra, id.clone()))
    });
    row()
        .key("speed")
        .padding(2.0)
        .radius(size::CONTROL_RADIUS)
        .fill(faint(t.input, 0.4))
        .role("radiogroup")
        .label(title)
        .focus_group()
        .focus_group_axis(FocusGroupAxis::Both)
        .no_focus_follows()
        .children(parts)
}
