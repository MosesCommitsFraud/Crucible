//! The button that says which model gets the message, and the window it opens.

use crucible_kit::{Look, Texts, well};
use crucible_proto::Extra;
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, FocusGroupAxis, Tx, col, icon, row, text};
use rune_kit::{Placement, Popover};

use super::options::{Group, bars, reasoning, speeds};
use super::{Picker, Wish, column, current, models, picked, rail, short_name, strength};
use crate::app::App;
use crate::emblem::account_sign;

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

/// What is set, as the buttons below the field say it.
struct Said {
    names: String,
    effort: Option<String>,
    /// How many bars of how many are full. One above them all keeps its name.
    bars: Option<(usize, usize)>,
    speed: Option<String>,
}

fn said(app: &App, texts: &Texts) -> Option<(Said, String)> {
    let model = current(app)?;
    let group = reasoning(app).filter(|it| it.extra.is_none());
    let level = group.as_ref().map_or(0, |it| it.chosen(&app.setup()));
    let effort = group.as_ref().map(|it| it.name(current(app), it.choices[level].as_deref(), texts));
    let bars = group.as_ref().and_then(|it| bars(&it.choices, level)).filter(|it| it.0 <= it.1);
    // A faster one costs more, so it is always in sight.
    let speed = app.setup().extras.get(&Extra::Speed).filter(|it| *it != "default").cloned();
    let speed = speed.zip(speeds(app)).map(|(it, group)| group.name(current(app), Some(&it), texts));
    let others = app.others();
    let names = std::iter::once(model).chain(others.iter().filter_map(|(account, setup)| {
        account.models.iter().find(|it| Some(&it.id) == setup.model.as_ref())
    }));
    let names: Vec<&str> = names.map(|it| short_name(&it.name)).collect();
    Some((Said { names: named(&names, texts), effort, bars, speed }, names.join(", ")))
}

/// Between the edges of such a button, its sign and its words.
const SIDE: f32 = 8.0;
const GAP: f32 = 6.0;
const SIGN: f32 = 14.0;
/// The most of the names, with room for words and without.
const MOST: f32 = 160.0;
const LEAST: f32 = 110.0;

/// How wide [`picker`] wants to be.
pub fn wide(app: &App, look: &Look, worded: bool) -> f32 {
    let Some((said, _)) = said(app, look.texts) else { return 0.0 };
    let words = |it: &str| rune::text::measure(it, &[], font::SMALL, None).0.ceil();
    let button = |it: f32| 2.0 * SIDE + SIGN + GAP + it;
    // Those of the others lie on the first one.
    let signs = app.others().len().min(NAMED) as f32 * (SIGN - 4.0);
    let effort =
        said.effort.as_deref().map_or(0.0, |it| if worded { button(words(it)) } else { button(0.0) });
    button(words(&said.names).min(if worded { MOST } else { LEAST }))
        + signs
        + effort
        + said.speed.map_or(0.0, |_| 12.0 + GAP)
}

/// Which model gets the message, and how hard it thinks. Both open the same window, each at its part of it.
pub fn picker(app: &App, look: &Look, worded: bool, layer: &mut Vec<El>) -> Vec<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let Some((said, names)) = said(app, texts) else { return Vec::new() };
    let shown = app.picker.as_ref().filter(|it| it.wish == Wish::Message);
    let open = shown.is_some();
    let others = app.others();
    let accounts = app.account().into_iter().chain(others.iter().map(|it| it.0)).take(NAMED + 1);
    let signs = accounts.enumerate().map(|(at, it)| {
        // They lie on each other like cards.
        let sign = account_sign(app, it, t.background, look, SIGN).key(format!("agent-{at}"));
        sign.ml(if at == 0 { 0.0 } else { -4.0 })
    });
    let ink = if open { t.foreground } else { t.muted_foreground };
    let word = |it: String| text(it).font(font::SMALL).color(ink).group_color(t.foreground);
    let button = || {
        let face = row().h(size::TARGET).px(SIDE).gap(GAP).min_w(0.0).center_y().radius(size::CONTROL_RADIUS);
        let face = face.hover_group().hover_fill(t.accent).cursor(Cursor::Pointer);
        face.role("button").focusable(true).expanded(open)
    };
    // Without an effort the model says itself that it is a fast one.
    let bolt = || icon(&icons::BOLT, 12.0).key("speed").color(ink).a11y_hidden();
    let fast = said.speed.is_some();
    let alone = (fast && said.effort.is_none()).then(bolt);
    let most = if worded { MOST } else { LEAST };
    let trigger = button()
        .shrink()
        .label(format!("{}: {names}", texts.model))
        .child(row().key("signs").children(signs))
        .child(word(said.names).key("model").truncate().max_w(most).shrink())
        .children(alone)
        .on_press(move |app: &mut App, tx: &mut Tx| if open { app.close_picker() } else { app.pick(tx) });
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
    let speed = said.speed.as_ref().map(|it| format!(", {}: {it}", texts.extra_speed));
    let effort = said.effort.map(|it| {
        let label = format!("{}: {it}{}", texts.effort, speed.unwrap_or_default());
        // The name says more than the bars, so it stays where it has room, unless the user wants those.
        let named = said.bars.is_none() || !app.settings.effort_bars;
        let sign = match said.bars.filter(|_| !(worded && named)) {
            Some((level, most)) => strength(level, most, ink),
            None => icon(&icons::GAUGE, SIGN).color(ink).group_color(t.foreground).a11y_hidden(),
        };
        let words = (worded && named).then(|| word(it).key("said"));
        let effort = button().key("effort-trigger").label(label.clone()).help(label);
        effort.child(sign.key("sign")).children(words).children(fast.then(bolt)).on_press(
            move |app: &mut App, tx: &mut Tx| if open { app.close_picker() } else { app.pick_effort(tx) },
        )
    });
    std::iter::once(trigger).chain(effort).collect()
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
    col().w_full().min_h(0.0).shrink().padding(1.0).child(choices).children(foot(app, look))
}

/// How fast the model answers and what the agent may do without asking.
/// How fast the model answers, where that can be chosen.
fn foot(app: &App, look: &Look) -> Option<El> {
    let t = &look.theme.t;
    let speeds = speeds(app)?;
    let foot = row().key("foot").w_full().h(45.0).px(12.0).center_y().fill(faint(t.muted, 0.4));
    let foot = foot.border_sides([1.0, 0.0, 0.0, 0.0], faint(t.border, 0.7));
    Some(foot.child(speed(app, speeds, look)))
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
