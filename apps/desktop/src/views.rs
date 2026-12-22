//! What a list with filters shows can be kept under a name, and looked at again later.

use crucible_kit::{Button, Kind, Look, Size, separator, well};
use crucible_theme::{font, icons};
use rune::{El, TextEdit, Tx, col, icon, row, text};
use rune_kit::{Menu, MenuItem, MenuState, TextInput};
use serde::{Deserialize, Serialize};

use crate::app::App;
use crate::sheet::Sheet;
use crate::sidebar::menu_item;

/// How long a name gets.
const LONGEST: usize = 80;
const WIDTH: f32 = 512.0;
/// Between a button and its menu.
pub const GAP: f32 = 4.0;
const FIELD: &str = "view-name";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct View<T> {
    pub name: String,
    pub wanted: T,
}

/// Those of one list.
pub struct Views<T> {
    pub kept: Vec<View<T>>,
    /// The one that was chosen last, also while the list shows something else by now.
    chosen: Option<String>,
    menu: MenuState,
    naming: Option<Naming>,
}

impl<T> Default for Views<T> {
    fn default() -> Self {
        Self { kept: Vec::new(), chosen: None, menu: MenuState::default(), naming: None }
    }
}

struct Naming {
    /// The one that gets another name. Otherwise it is a new one.
    of: Option<String>,
    name: TextEdit,
}

/// How a list calls its views.
pub struct Said {
    pub all: &'static str,
    pub save: &'static str,
    pub rename: &'static str,
    pub example: &'static str,
}

/// A list whose views are kept.
pub trait Viewed: Clone + PartialEq + 'static {
    const KEY: &'static str;

    fn views(app: &App) -> &Views<Self>;
    fn views_mut(app: &mut App) -> &mut Views<Self>;
    /// What the list shows now.
    fn now(app: &App) -> &Self;
    fn show(self, app: &mut App);
    fn said(look: &Look) -> Said;
    /// A name for what is shown, if it has an obvious one.
    fn suggestion(&self, look: &Look) -> &'static str;
}

enum Wrong {
    Empty,
    Long,
    Taken,
}

impl<T: Viewed> Views<T> {
    /// The view that is shown, and whether the list shows something else by now.
    fn shown(&self, now: &T) -> Option<(&View<T>, bool)> {
        let chosen = self.kept.iter().find(|it| Some(&it.name) == self.chosen.as_ref());
        let view = chosen.or_else(|| self.kept.iter().find(|it| it.wanted == *now))?;
        Some((view, view.wanted != *now))
    }

    /// Before the list changes: the view it shows by chance counts as the chosen one from now on.
    pub fn hold(&mut self, now: &T) {
        self.chosen = self.shown(now).map(|it| it.0.name.clone());
    }

    fn wrong(&self) -> Option<Wrong> {
        let naming = self.naming.as_ref()?;
        let name = naming.name.text.trim();
        let same = |it: &&View<T>| {
            it.name.to_lowercase() == name.to_lowercase() && Some(&it.name) != naming.of.as_ref()
        };
        if name.is_empty() {
            Some(Wrong::Empty)
        } else if name.chars().count() > LONGEST {
            Some(Wrong::Long)
        } else {
            self.kept.iter().any(|it| same(&it)).then_some(Wrong::Taken)
        }
    }
}

fn name_view<T: Viewed>(app: &mut App, of: Option<String>, name: &str, tx: &mut Tx) {
    T::views_mut(app).naming = Some(Naming { of, name: TextEdit::new(name) });
    tx.focus_when_shown(FIELD, true);
}

fn save<T: Viewed>(app: &mut App) {
    let now = T::now(app).clone();
    let views = T::views_mut(app);
    if views.wrong().is_some() {
        return;
    }
    let Some(naming) = views.naming.take() else { return };
    let name = naming.name.text.trim().to_owned();
    match views.kept.iter_mut().find(|it| Some(&it.name) == naming.of.as_ref()) {
        Some(view) => view.name.clone_from(&name),
        None => views.kept.push(View { name: name.clone(), wanted: now }),
    }
    views.chosen = Some(name);
}

/// A line between the parts of a menu, which does not reach its edges.
pub fn rule(look: &Look) -> El {
    row().w_full().px(8.0).py(4.0).child(separator(look))
}

pub fn menu<T: Viewed>(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let (t, texts, said) = (&look.theme.t, look.texts, T::said(look));
    let views = T::views(app);
    let shown = views.shown(T::now(app));
    let name = shown.map_or(texts.views, |it| it.0.name.as_str());
    let arrow = icon(&icons::CHEVRON_DOWN, 12.0).color(t.muted_foreground).mx(-2.0).a11y_hidden();
    let changed = shown.is_some_and(|it| it.1);
    let star = changed.then(|| text("*").key("changed").font(font::UI_MEDIUM).label(texts.view_changed));
    let face = Button::new(name)
        .glyph(&icons::BOOKMARK)
        .kind(Kind::Outline)
        .help(name)
        .said(said.all)
        .on(views.menu.is_open());
    let face = face.face(look).max_w(224.0).children(star).child(arrow);
    // Nothing is a line between them.
    let mut entries: Vec<Option<MenuItem>> = Vec::new();
    for view in &views.kept {
        let on = shown.is_some_and(|it| it.0.name == view.name && !it.1);
        let sign = if on { &icons::CHECK } else { &icons::BOOKMARK };
        let (name, wanted) = (view.name.clone(), view.wanted.clone());
        let item = menu_item(look, sign, view.name.clone(), &format!("view-{}", view.name));
        entries.push(Some(item.on_select(move |app: &mut App| {
            T::views_mut(app).chosen = Some(name.clone());
            wanted.clone().show(app);
        })));
    }
    if !views.kept.is_empty() {
        entries.push(None);
    }
    let suggestion = T::now(app).suggestion(look);
    let new = menu_item(look, &icons::PLUS, texts.save_view, "save-view");
    entries.push(Some(new.on_select_tx(move |app: &mut App, tx| {
        name_view::<T>(app, None, suggestion, tx);
    })));
    if let Some((view, changed)) = shown {
        entries.extend(acts::<T>(&view.name, changed, look).map(Some));
    }
    let menu = Menu::new(T::KEY).label(said.all).trigger(face).gutter(GAP);
    let menu = menu.open_state(&views.menu, |app: &mut App| &mut T::views_mut(app).menu);
    let menu = entries.into_iter().fold(menu, |menu, it| match it {
        Some(item) => menu.item(item),
        None => menu.custom(rule(look)),
    });
    menu.build(&look.theme.kit, layer)
}

/// What can be done with the view that is shown.
fn acts<T: Viewed>(name: &str, changed: bool, look: &Look) -> impl Iterator<Item = MenuItem> {
    let texts = look.texts;
    let of = name.to_owned();
    let update = MenuItem::new(texts.update_view).key("update-view").on_select(move |app: &mut App| {
        let now = T::now(app).clone();
        if let Some(view) = T::views_mut(app).kept.iter_mut().find(|it| it.name == of) {
            view.wanted = now;
        }
    });
    let of = name.to_owned();
    let rename =
        MenuItem::new(texts.rename_view).key("rename-view").on_select_tx(move |app: &mut App, tx| {
            name_view::<T>(app, Some(of.clone()), &of, tx);
        });
    let of = name.to_owned();
    let delete = MenuItem::new(texts.delete_view).key("delete-view").danger(true);
    let delete = delete.on_select(move |app: &mut App| {
        let views = T::views_mut(app);
        views.kept.retain(|it| it.name != of);
        views.chosen = None;
    });
    changed.then_some(update).into_iter().chain([rename, delete])
}

pub fn dialog<T: Viewed>(app: &App, look: &Look, layer: &mut Vec<El>) {
    let views = T::views(app);
    let Some(naming) = &views.naming else { return };
    let (t, texts, said) = (&look.theme.t, look.texts, T::said(look));
    let wrong = views.wrong();
    let field = TextInput::new(&naming.name)
        .plain()
        .label(texts.view_name)
        .placeholder(said.example)
        .text_style(font::UI)
        .width(None)
        .on_edit(|app: &mut App| {
            let naming = T::views_mut(app)
                .naming
                .get_or_insert_with(|| Naming { of: None, name: TextEdit::default() });
            &mut naming.name
        })
        .on_submit(|app: &mut App, _| save::<T>(app))
        .build(&look.theme.kit)
        .key(FIELD);
    let words = wrong.as_ref().filter(|_| !naming.name.text.is_empty()).map(|it| match it {
        Wrong::Empty => texts.view_unnamed.to_owned(),
        Wrong::Long => texts.view_too_long.replacen("{}", &LONGEST.to_string(), 1),
        Wrong::Taken => texts.view_taken.to_owned(),
    });
    let words = words.map(|it| {
        let said = text(it).key("wrong").font(font::UI).color(t.destructive_foreground).wrap();
        said.live_region(rune::LiveRegion::Assertive)
    });
    let body = col()
        .gap(8.0)
        .child(text(texts.view_name).key("label").font(font::UI_MEDIUM).color(t.foreground))
        .child(
            well(look).key("field").w_full().h(32.0).px(8.0).child(row().grow(1.0).min_w(0.0).child(field)),
        )
        .children(words);
    let back = |app: &mut App| T::views_mut(app).naming = None;
    let buttons = vec![
        Button::new(texts.cancel).kind(Kind::Outline).size(Size::Usual).build(look, back).key("cancel"),
        Button::new(texts.save)
            .kind(Kind::Main)
            .size(Size::Usual)
            .enabled(wrong.is_none())
            .build(look, save::<T>)
            .key("act"),
    ];
    let title = if naming.of.is_some() { said.rename } else { said.save };
    Sheet { key: "view", title, why: texts.view_detail, width: WIDTH, body: Some(body), buttons, back }.fill(
        |_, _, _| false,
        look,
        layer,
    );
}
