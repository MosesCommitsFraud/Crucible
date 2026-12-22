//! The models of an account: which are favourites, which are offered where a model is chosen, and for what work.

use crucible_kit::{Button, Kind, Look, Size, ground};
use crucible_proto::{Account, Extra, Model, ModelClass};
use crucible_theme::{font, icons, size};
use rune::{El, TextStyle, Tx, col, icon, row, text};
use rune_kit::{ControlSize, Menu, MenuItem, Placement, Switch, TextInput};

use super::super::lines::held;
use super::detail;
use crate::app::App;

/// From more than so many on, one can look for a model by its name.
const MANY: usize = 8;

#[derive(Clone, Copy, PartialEq)]
enum Kin {
    Starred,
    Offered,
    Hidden,
}

fn of(account: &Account, model: &Model) -> (String, String) {
    (account.id.clone(), model.id.clone())
}

fn kin(app: &App, account: &Account, model: &Model) -> Kin {
    let of = of(account, model);
    let hidden = app.agents.placed.get(&of).copied().unwrap_or_else(|| app.hidden.contains(&of));
    match (app.starred.contains(&of), hidden) {
        (true, _) => Kin::Starred,
        (_, true) => Kin::Hidden,
        _ => Kin::Offered,
    }
}

pub fn section(app: &App, account: &Account, look: &Look, head: El, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let small = |key: &str, it: &str| {
        text(it.to_owned()).key(key.to_owned()).font(font::SMALL).color(t.muted_foreground).wrap()
    };
    let models = &account.models;
    let filters = models.len() > MANY;
    let sought = app.agents.filter.text.trim().to_lowercase();
    let sought = if filters { sought } else { String::new() };
    let fits = |it: &&Model| {
        sought.is_empty() || [&it.name, &it.id].iter().any(|it| it.to_lowercase().contains(&sought))
    };
    let mut shown: Vec<&Model> = models.iter().filter(fits).collect();
    shown.sort_by_key(|it| kin(app, account, it) as u8);
    let nothing = shown.is_empty().then(|| {
        let said = if models.is_empty() { texts.no_models_yet } else { texts.no_model_fits };
        row().key("none").w_full().px(8.0).py(8.0).child(small("said", said))
    });
    let starred = models.iter().any(|it| kin(app, account, it) == Kin::Starred);
    let mut rows = Vec::new();
    let mut before = None;
    for it in shown {
        let now = kin(app, account, it);
        if before != Some(now) {
            let name = match now {
                Kin::Starred => Some(texts.starred),
                Kin::Offered => starred.then_some(texts.all_models),
                Kin::Hidden => Some(texts.hidden_models),
            };
            let above = if before.is_none() { 4.0 } else { 20.0 };
            rows.extend(name.map(|name| {
                let name = text(name).font(font::TINY).color(t.muted_foreground);
                row().key(format!("kin-{}", now as u8)).px(8.0).pt(above).pb(6.0).child(name)
            }));
            before = Some(now);
        }
        rows.push(line(app, account, it, look, layer));
    }
    let list = col().key("list").w_full().mt(8.0).role("list").label(texts.models);
    let list = list.children(nothing).children(rows);
    let body = col()
        .key("models-of")
        .w_full()
        .px(8.0)
        .py(12.0)
        .child(row().w_full().px(8.0).pb(12.0).child(small("about", texts.models_about).grow(1.0).w(0.0)))
        .child(head_of(app, account, filters, look))
        .child(list);
    detail::section(look, "models", head, vec![body])
}

/// The search, and what is done with all of them.
fn head_of(app: &App, account: &Account, filters: bool, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let models = &account.models;
    let count = |kind| models.iter().filter(|it| kin(app, account, it) == kind).count();
    let hidden = models.iter().filter(|it| app.hidden.contains(&of(account, it))).count();
    let mut said = (texts.models_count)(models.len());
    if count(Kin::Starred) > 0 {
        said = format!("{said} · {}", (texts.starred_count)(count(Kin::Starred)));
    }
    if hidden > 0 {
        said = format!("{said} · {}", (texts.hidden_count)(hidden));
    }
    let none = hidden == models.len();
    let id = account.id.clone();
    let all = Button::new(if none { texts.offer_all } else { texts.offer_none })
        .kind(Kind::GhostMuted)
        .size(Size::Xs)
        .build(look, move |app: &mut App| app.offer_all(&id, none))
        .key("offer");
    let all = (!models.is_empty()).then_some(all);
    let filter = filters.then(|| {
        TextInput::new(&app.agents.filter)
            .label(texts.filter_models)
            .placeholder(texts.filter_models)
            .on_edit(|app: &mut App| &mut app.agents.filter)
            .build(&look.theme.kit)
            .key("filter-models")
            .w(224.0)
            .h(28.0)
            .fill(ground(look))
            .border(1.0, t.input)
    });
    let said = text(said).key("count").font(font::SMALL).color(t.muted_foreground);
    let count = row().key("counted").gap(8.0).center_y().children(all).child(said);
    row()
        .key("tools")
        .w_full()
        .min_h(28.0)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .justify_between()
        .flex_wrap()
        .children(filter)
        .child(count)
}

fn line(app: &App, account: &Account, model: &Model, look: &Look, layer: &mut Vec<El>) -> El {
    const NAME: f32 = 0.9;
    const SLUG: TextStyle = TextStyle { size: 11.0, line_height: 16.0, ..font::CODE };
    let (t, texts) = (&look.theme.t, look.texts);
    let faint = t.muted_foreground.alpha(t.muted_foreground.a * 0.7);
    let is = kin(app, account, model);
    let hidden = app.hidden.contains(&of(account, model));
    let (glyph, ink, label) = match is {
        Kin::Starred => (&icons::STAR_FILLED, t.warning, texts.unstar),
        _ => (&icons::STAR, t.muted_foreground, texts.star),
    };
    let which = of(account, model);
    let star = Button::sign(glyph, label)
        .said(&format!("{label}: {}", model.name))
        .kind(Kind::GhostMuted)
        .size(Size::Xs)
        .sign_size(12.0)
        .ink(ink)
        .build(look, move |app: &mut App| app.star(&which.0, &which.1))
        .key("star")
        .mx(-2.0);
    let ink = if hidden { t.muted_foreground } else { t.foreground.alpha(t.foreground.a * NAME) };
    let name = text(model.name.clone()).key("name").font(font::SMALL).color(ink).truncate();
    let slug = (model.name != model.id)
        .then(|| text(model.id.clone()).key("slug").font(SLUG).color(faint).truncate().shrink());
    let named = row().key("named").grow(1.0).w(0.0).gap(8.0).center_y().child(name).children(slug);
    let fast = model.offers.iter().any(|it| it.extra == Extra::Speed);
    let fast = fast.then(|| text(texts.fast_mode).key("fast").font(font::TINY).color(faint));
    let class = app.agents.classes.is_some().then(|| class(app, account, model, look, layer));
    let which = of(account, model);
    let switch = Switch::new(!hidden)
        .key("choice")
        .label(texts.offers_model.replacen("{}", &model.name, 1))
        .hide_label()
        .control_size(ControlSize::Small)
        .on_toggle_tx(move |app: &mut App, _: &mut Tx| {
            let hidden = app.hidden.remove(&which);
            if !hidden {
                app.hidden.insert(which.clone());
            }
            app.agents.placed.entry(which.clone()).or_insert(hidden);
        })
        .build(&look.theme.kit)
        .min_h(size::TARGET)
        .center_y();
    let switch = switch.help(if hidden { texts.model_hidden } else { texts.model_offered });
    let line = row()
        .key(format!("model-{}-{}", account.id, model.id))
        .w_full()
        .h(28.0)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(6.0)
        .hover(t.muted.alpha(t.muted.a * 0.3))
        .role("listitem")
        .child(star)
        .child(named)
        .children(fast)
        .children(class)
        .child(switch);
    if hidden { line.opacity(0.5) } else { line }
}

/// For what work a model is taken where only the class is named.
fn class(app: &App, account: &Account, model: &Model, look: &Look, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let names =
        [texts.no_class, texts.class_strong, texts.class_medium, texts.class_cheap, texts.class_local];
    let classes = app.agents.classes.iter().flatten();
    let now = classes.into_iter().find(|it| it.account == account.id && it.model == model.id);
    let at =
        now.and_then(|now| ModelClass::ALL.iter().position(|it| *it == now.class)).map_or(0, |it| it + 1);
    let which = of(account, model);
    let arrow = icon(&icons::CHEVRON_DOWN, 12.0).color(t.muted_foreground).a11y_hidden();
    let words = text(if at == 0 { texts.model_class } else { names[at] }).font(font::TINY);
    let words = words.color(if at == 0 { t.muted_foreground } else { t.foreground });
    let trigger = row()
        .key("class")
        .h(size::TARGET)
        .px(6.0)
        .gap(2.0)
        .center_y()
        .radius(6.0)
        .hover_fill(t.accent)
        .cursor(rune::Cursor::Pointer)
        .help(texts.model_class)
        .child(words)
        .child(arrow);
    let state = app.agents.classing.get(&which).cloned().unwrap_or_default();
    let open = which.clone();
    let mut menu = Menu::new(format!("class-{}-{}", which.0, which.1))
        .label(format!("{}: {}", texts.model_class, model.name))
        .trigger(trigger)
        .placement(Placement::BottomEnd)
        .open_state(&state, move |app: &mut App| app.agents.classing.entry(open.clone()).or_default());
    for (place, name) in names.into_iter().enumerate() {
        let which = which.clone();
        let class = place.checked_sub(1).and_then(|it| ModelClass::ALL.get(it).copied());
        menu = menu.item(
            MenuItem::new(name)
                .key(format!("class-{place}"))
                .radio(at == place)
                .on_select(move |app: &mut App| app.classify(&which.0, &which.1, class)),
        );
    }
    held(look, menu.build(&look.theme.kit, layer))
}

impl App {
    /// Whether the models of an account are offered where one is chosen, all at once.
    fn offer_all(&mut self, account: &str, offered: bool) {
        self.agents.placed.clear();
        let Some(found) = self.accounts.iter().find(|it| it.id == account) else { return };
        for model in &found.models {
            let of = of(found, model);
            if offered {
                self.hidden.remove(&of);
            } else {
                self.hidden.insert(of);
            }
        }
    }
}
