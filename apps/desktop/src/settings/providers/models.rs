//! The models of an account: which are favourites, which are offered where a model is chosen, and for what work.

use crucible_kit::{Button, Kind, Look, Size, ground};
use crucible_proto::{Account, Extra, Model, ModelClass};
use crucible_theme::{font, icons, size};
use rune::{El, TextStyle, Tx, col, icon, row, text};
use rune_kit::{ControlSize, Menu, MenuItem, Placement, Switch, TextInput};

use super::super::lines::held;
use super::{custom, detail};
use crate::agents::models::{is_hidden, is_starred, ordered};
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
    let placed = app.agents.placed.get(&of(account, model)).copied();
    let hidden = !model.custom && placed.unwrap_or_else(|| is_hidden(app, account, model));
    match (is_starred(app, account, model), hidden) {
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
    let models = shown(app, account);
    let filters = models.len() > MANY;
    let sought = app.agents.filter.text.trim().to_lowercase();
    let sought = if filters { sought } else { String::new() };
    let fits = |it: &Model| {
        sought.is_empty() || [&it.name, &it.id].iter().any(|it| it.to_lowercase().contains(&sought))
    };
    let kins: Vec<Kin> = models.iter().map(|it| kin(app, account, it)).collect();
    let fitting: Vec<usize> = (0..models.len()).filter(|at| fits(&models[*at])).collect();
    let nothing = fitting.is_empty().then(|| {
        let said = if models.is_empty() { texts.no_models_yet } else { texts.no_model_fits };
        row().key("none").w_full().px(8.0).py(8.0).child(small("said", said))
    });
    let starred = kins.contains(&Kin::Starred);
    let reasons = models.iter().any(|it| !it.custom && !it.efforts_in(account).is_empty());
    let mut rows = Vec::new();
    let mut before = None;
    for at in fitting {
        let (it, now) = (&models[at], kins[at]);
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
        let near = |at: Option<usize>| at.is_some_and(|at| kins.get(at) == Some(&now));
        let about = Line {
            // Among those of its kind, and only while all of them are there.
            moves: sought.is_empty().then(|| [near(at.checked_sub(1)), near(Some(at + 1))]),
            hidden: is_hidden(app, account, it),
            starred: now == Kin::Starred,
            thoughtless: reasons && !it.custom && it.efforts_in(account).is_empty(),
        };
        rows.push(line(app, account, it, about, look, layer));
        rows.extend(custom::editor(app, account, it, look, layer));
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
        .child(list)
        .children(custom::adding(app, account, look));
    detail::section(look, "models", head, vec![body])
}

/// The search, and what is done with all of them.
fn head_of(app: &App, account: &Account, filters: bool, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let models = &account.models;
    let count = |kind| models.iter().filter(|it| kin(app, account, it) == kind).count();
    let hidden = models.iter().filter(|it| is_hidden(app, account, it)).count();
    let mut said = (texts.models_count)(models.len());
    if count(Kin::Starred) > 0 {
        said = format!("{said} · {}", (texts.starred_count)(count(Kin::Starred)));
    }
    if hidden > 0 {
        said = format!("{said} · {}", (texts.hidden_count)(hidden));
    }
    let theirs: Vec<String> = models.iter().filter(|it| !it.custom).map(|it| it.id.clone()).collect();
    let none = hidden == theirs.len();
    let id = account.id.clone();
    let any = !theirs.is_empty();
    let all = Button::new(if none { texts.offer_all } else { texts.offer_none })
        .kind(Kind::GhostMuted)
        .size(Size::Xs)
        .build(look, move |app: &mut App| {
            app.agents.placed.clear();
            app.offer_models(&id, &theirs, none);
        })
        .key("offer");
    let all = any.then_some(all);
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
    // This one only has the models that it names, and no program says which of the others there are.
    let own = account.setup.is_some() && account.provider != "antigravity";
    let add = (own && app.agents.custom.adding.is_none()).then(|| {
        let add = Button::new(texts.add_custom).glyph(&icons::PLUS).sign_size(12.0);
        let add = add.kind(Kind::GhostMuted).size(Size::Xs).build(look, App::start_custom);
        // Its words end where the switches do.
        row().key("adds").mr(-8.0).child(held(look, add.key("add-custom")))
    });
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
        .children(add)
}

/// Those that the agent names and the user's own, in their order, and favourites that are not there any more.
fn shown(app: &App, account: &Account) -> Vec<Model> {
    let mut models: Vec<Model> = ordered(account).into_iter().cloned().collect();
    let starred = account.setup.iter().flat_map(|it| &it.starred);
    let gone: Vec<_> = starred.filter(|id| models.iter().all(|it| it.id != **id)).collect();
    models.extend(gone.into_iter().map(|id| Model::new(id, id)));
    models.sort_by_key(|it| kin(app, account, it) as u8);
    models
}

/// What there is to know about a model besides itself.
#[derive(Clone, Copy)]
struct Line {
    /// Whether it can go up and down.
    moves: Option<[bool; 2]>,
    hidden: bool,
    starred: bool,
    /// It does not reason, although others do.
    thoughtless: bool,
}

fn line(app: &App, account: &Account, model: &Model, about: Line, look: &Look, layer: &mut Vec<El>) -> El {
    const NAME: f32 = 0.9;
    const SLUG: TextStyle = TextStyle { size: 11.0, line_height: 16.0, ..font::CODE };
    let (t, texts) = (&look.theme.t, look.texts);
    let faint = t.muted_foreground.alpha(t.muted_foreground.a * 0.7);
    let Line { hidden, .. } = about;
    let (glyph, ink, label) = match about.starred {
        true => (&icons::STAR_FILLED, t.warning, texts.unstar),
        false => (&icons::STAR, t.muted_foreground, texts.star),
    };
    let which = of(account, model);
    let star = Button::sign(glyph, label)
        .said(&format!("{label}: {}", model.name))
        .kind(Kind::GhostMuted)
        .size(Size::Xs)
        .sign_size(12.0)
        .ink(ink)
        .build(look, move |app: &mut App| app.star(None, &which.0, &which.1))
        .key("star")
        .mx(-2.0);
    let ink = if hidden { t.muted_foreground } else { t.foreground.alpha(t.foreground.a * NAME) };
    let name = text(model.name.clone()).key("name").font(font::SMALL).color(ink).truncate();
    let slug = (model.name != model.id)
        .then(|| text(model.id.clone()).key("slug").font(SLUG).color(faint).truncate().shrink());
    let tiny = |key: &str, it: String| text(it).key(key.to_owned()).font(font::TINY).color(faint);
    let own = model.custom.then(|| tiny("own", texts.custom_model.to_owned()));
    let named =
        row().key("named").grow(1.0).w(0.0).gap(8.0).center_y().child(name).children(slug).children(own);
    let fast = model.offers.iter().any(|it| it.extra == Extra::Speed).then_some(texts.fast_mode);
    let can: Vec<&str> = fast.into_iter().chain(about.thoughtless.then_some(texts.no_reasoning)).collect();
    let can = (!can.is_empty()).then(|| tiny("can", can.join(" · ")));
    let class = app.agents.classes.is_some().then(|| class(app, account, model, look, layer));
    let which = of(account, model);
    let switch = Switch::new(!hidden)
        .key("choice")
        .label(texts.offers_model.replacen("{}", &model.name, 1))
        .hide_label()
        .control_size(ControlSize::Small)
        .disabled(model.custom)
        .on_toggle_tx(move |app: &mut App, _: &mut Tx| {
            app.agents.placed.entry(which.clone()).or_insert(hidden);
            app.offer_models(&which.0, std::slice::from_ref(&which.1), hidden);
        })
        .build(&look.theme.kit)
        .min_h(size::TARGET)
        .center_y();
    let shown = match model.custom {
        true => texts.custom_always,
        false if hidden => texts.model_hidden,
        false => texts.model_offered,
    };
    // One that cannot be switched says nothing by itself.
    let switch = match model.custom {
        true => row().key("shown").help(shown).child(switch),
        false => switch.help(shown),
    };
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
        .children(can)
        .children(class)
        .children(acts(account, model, about, look))
        .child(switch);
    if hidden { line.opacity(0.5) } else { line }
}

/// Its place among the others, and what can be done with one of the user's own.
fn acts(account: &Account, model: &Model, about: Line, look: &Look) -> Option<El> {
    /// Room for four of them, so that the switches stand below each other.
    const WIDE: f32 = 88.0;
    let texts = look.texts;
    account.setup.as_ref()?;
    let named = |said: &str| said.replacen("{}", &model.name, 1);
    let sign = |glyph, help| Button::sign(glyph, help).kind(Kind::GhostMuted).size(Size::Micro);
    let mut all = Vec::new();
    let moves = about.moves.filter(|_| !about.hidden);
    for (up, can) in [true, false].into_iter().zip(moves.into_iter().flatten()) {
        let (glyph, help, said) = match up {
            true => (&icons::ARROW_UP, texts.move_up, texts.move_model_up),
            false => (&icons::ARROW_DOWN, texts.move_down, texts.move_model_down),
        };
        let sign = sign(glyph, help);
        let which = of(account, model);
        let act = move |app: &mut App| app.move_model(&which.0, &which.1, up);
        all.push(sign.said(&named(said)).enabled(can).build(look, act).key(if up {
            "model-up"
        } else {
            "model-down"
        }));
    }
    if model.custom {
        let edit = sign(&icons::PENCIL, texts.edit_custom);
        let id = model.id.clone();
        let act = move |app: &mut App, tx: &mut Tx| app.edit_custom(&id, tx);
        all.push(edit.said(&named(texts.edit_model)).build(look, act).key("model-edit"));
        let remove = sign(&icons::X, texts.remove_custom);
        let which = of(account, model);
        let act = move |app: &mut App| app.remove_custom(&which.0, &which.1);
        all.push(remove.said(&named(texts.remove_model)).build(look, act).key("model-remove"));
    }
    let acts = row().key("acts").min_w(WIDE).gap(2.0).justify_end().center_y().children(all);
    Some(held(look, acts))
}

impl App {
    /// Changes places with the one before or after it, as they are shown.
    fn move_model(&mut self, account: &str, model: &str, up: bool) {
        let Some(found) = self.accounts.iter().find(|it| it.id == account) else { return };
        let mut order: Vec<String> = shown(self, found).into_iter().map(|it| it.id).collect();
        let Some(at) = order.iter().position(|it| it == model) else { return };
        let to = if up { at.checked_sub(1) } else { Some(at + 1) };
        if let Some(to) = to.filter(|it| *it < order.len()) {
            order.swap(at, to);
            self.order_models(account, order);
        }
    }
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
