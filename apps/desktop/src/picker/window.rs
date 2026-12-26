//! The buttons that say which model gets the message and what it is told, each with a menu of its own.

use crucible_kit::{Look, Texts, well};
use crucible_proto::Extra;
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, Tx, col, icon, row, spacer, text};
use rune_kit::{Placement, Popover};

use super::options::{everything, reasoning, speeds, step};
use super::{Picker, Wish, current, gauge, models, picked, rail, short_name, told};
use crate::app::App;
use crate::emblem::account_sign;
use crate::usage;

/// Of the agents and their models.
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
    /// Which step of how many that is.
    step: Option<(usize, usize)>,
    speed: Option<String>,
}

fn said(app: &App, texts: &Texts) -> Option<(Said, String)> {
    let model = current(app)?;
    // Whatever it can be told is behind this button, so there is one as soon as there is anything.
    let group = reasoning(app).or_else(|| everything(app).into_iter().next());
    let level = group.as_ref().map_or(0, |it| it.chosen(&app.setup()));
    let effort = group.as_ref().map(|it| it.name(current(app), it.choices[level].as_deref(), texts));
    let step = group.as_ref().filter(|it| it.extra.is_none()).and_then(|it| step(&it.choices, level));
    // A speed that stands there already is not said twice.
    let speeds = speeds(app).filter(|_| group.as_ref().is_some_and(|it| it.extra != Some(Extra::Speed)));
    // A faster one costs more, so it is always in sight.
    let speed = app.setup().extras.get(&Extra::Speed).filter(|it| *it != "default").cloned();
    let speed = speed.zip(speeds).map(|(it, group)| group.name(current(app), Some(&it), texts));
    let others = app.others();
    let names = std::iter::once(model).chain(others.iter().filter_map(|(account, setup)| {
        account.models.iter().find(|it| Some(&it.id) == setup.model.as_ref())
    }));
    let names: Vec<&str> = names.map(|it| short_name(&it.name)).collect();
    Some((Said { names: named(&names, texts), effort, step, speed }, names.join(", ")))
}

/// Between the edges of such a button, its sign and its words.
const SIDE: f32 = 8.0;
const GAP: f32 = 6.0;
const SIGN: f32 = 14.0;
/// The mark of a faster answer, and between it and its word.
const BOLT: f32 = 12.0;
const CLOSE: f32 = 3.0;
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
    let speed = said.speed.map_or(0.0, |it| BOLT + GAP + if worded { words(&it) + CLOSE } else { 0.0 });
    button(words(&said.names).min(if worded { MOST } else { LEAST })) + signs + effort + speed
}

/// Which model gets the message, and beside it how hard that thinks. Each has a menu of its own.
pub fn picker(app: &App, look: &Look, worded: bool, layer: &mut Vec<El>) -> Vec<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let Some((said, names)) = said(app, texts) else { return Vec::new() };
    let shown = app.picker.as_ref().filter(|it| it.wish == Wish::Message);
    let (lists, tells) = (shown.filter(|it| !it.tells), shown.is_some_and(|it| it.tells));
    let others = app.others();
    let accounts = app.account().into_iter().chain(others.iter().map(|it| it.0)).take(NAMED + 1);
    let signs = accounts.enumerate().map(|(at, it)| {
        // They lie on each other like cards.
        let sign = account_sign(app, it, t.background, look, SIGN).key(format!("agent-{at}"));
        sign.ml(if at == 0 { 0.0 } else { -4.0 })
    });
    let ink = |open: bool| if open { t.foreground } else { t.muted_foreground };
    let word = |it: String, open: bool| text(it).font(font::SMALL).color(ink(open)).group_color(t.foreground);
    let button = |open: bool| {
        let face = row().h(size::TARGET).px(SIDE).gap(GAP).min_w(0.0).center_y().radius(size::CONTROL_RADIUS);
        let face = face.hover_group().hover_fill(look.theme.calm.rest).cursor(Cursor::Pointer);
        face.role("button").focusable(true).expanded(open)
    };
    let popover = |key: &str, open: bool, label: &str| {
        Popover::new(key)
            .label(label)
            .open(open)
            .placement(Placement::TopEnd)
            .boundary(crate::view::BELOW_BAR)
            .padding(0.0)
            .on_key(App::picker_key)
            .on_close(App::close_picker)
    };
    let open = lists.is_some();
    let most = if worded { MOST } else { LEAST };
    let trigger = button(open)
        .shrink()
        .label(format!("{}: {names}", texts.model))
        .child(row().key("signs").children(signs))
        .child(word(said.names, open).key("model").truncate().max_w(most).shrink())
        .on_press(move |app: &mut App, tx: &mut Tx| if open { app.close_picker() } else { app.pick(tx) });
    let mut models = popover("picker", open, texts.choose_model).trigger(trigger).width(MODELS + 2.0);
    if let Some(picker) = lists {
        models = models.child(body(app, picker, look));
    }
    let models = models.build(&look.theme.kit, layer);
    let speed = said.speed.as_ref().map(|it| format!(", {}: {it}", texts.extra_speed));
    let effort = said.effort.map(|it| {
        let label = format!("{}: {it}{}", texts.effort, speed.unwrap_or_default());
        let sign = gauge(said.step, SIGN, ink(tells)).group_color(t.foreground);
        let bolt = icon(&icons::BOLT, BOLT).key("sign").color(ink(tells)).group_color(t.foreground);
        let fast = said.speed.map(|it| {
            let words = worded.then(|| word(it, tells).key("said"));
            row().key("speed").gap(CLOSE).center_y().child(bolt.a11y_hidden()).children(words)
        });
        let words = worded.then(|| word(it, tells).key("said"));
        let trigger = button(tells).label(label.clone()).help(label);
        let trigger = trigger.child(sign.key("sign")).children(words).children(fast).on_press(
            move |app: &mut App, tx: &mut Tx| if tells { app.close_picker() } else { app.pick_effort(tx) },
        );
        let mut menu = popover("effort", tells, texts.effort).trigger(trigger).width(told::WIDTH + 2.0);
        if tells {
            menu = menu.child(told::told(app, look));
        }
        menu.build(&look.theme.kit, layer)
    });
    std::iter::once(models).chain(effort).collect()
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
        .focus_ring(1.0, -1.0, look.theme.calm.ring)
        .children(sign)
        .child(text(said.to_owned()).key("model").font(font::UI).color(t.foreground).truncate().shrink())
        .on_press(
            move |app: &mut App, tx: &mut Tx| {
                if open { app.close_picker() } else { app.pick_for(wish, tx) }
            },
        );
    let face = if open { face } else { face.hover_fill(look.theme.calm.held) };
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

fn body(app: &App, picker: &Picker, look: &Look) -> El {
    let models = agents(app, picker, look).h(HEIGHT).shrink();
    // The line around the window lies on what is in it.
    col().w_full().min_h(0.0).shrink().padding(1.0).child(models).children(foot(app, look))
}

/// What is left for the chosen model, where its agent has said it.
fn foot(app: &App, look: &Look) -> Option<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let (account, model) = app.account().zip(current(app))?;
    let now = (app.clock)();
    let limit = usage::limit_for(&app.limits_of(&account.id), &model.name)?.clone();
    let (percent, tone) = usage::remaining(&limit, app.settings.shows_used, now, look);
    let what = if app.settings.shows_used { texts.limit_used } else { texts.limit_left };
    let said = format!("{} {}", usage::named(&limit, texts), what.replacen("{}", &percent, 1));
    let again = limit.resets.filter(|it| *it > now);
    let again = again.map(|it| texts.limit_resets_in.replacen("{}", &usage::span(it - now, texts), 1));
    let small = |it: String| text(it).font(font::even(font::SMALL));
    let foot = row().key("foot").w_full().h(33.0).px(12.0).gap(8.0).center_y().fill(faint(t.muted, 0.4));
    Some(
        foot.border_sides([1.0, 0.0, 0.0, 0.0], faint(t.border, 0.7))
            .child(small(said).key("left").color(tone.unwrap_or(t.muted_foreground)).truncate().shrink())
            .child(spacer())
            .children(again.map(|it| small(it).key("again").color(t.muted_foreground))),
    )
}
