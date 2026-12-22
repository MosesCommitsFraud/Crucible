//! Themes that belong together, such as all of one extension. They share a card, which shows one of them at a time
//! and fans out the others.

use std::collections::HashMap;

use crucible_kit::{Button, Kind, Look};
use crucible_theme::{font, size};
use rune::{Cursor, El, ScrollSpec, col, el, row, text};
use rune_kit::Checkbox;

use super::{Choice, Own, Themes};
use crate::app::App;
use crate::confirm::Confirm;
use crate::settings::small_balls;
use crate::sheet::Sheet;

/// The version of a collection whose themes are fanned out.
type Fan = (String, bool);

#[derive(Default)]
pub struct Shown {
    /// Which theme of each collection its card is about.
    of: HashMap<String, u32>,
    fan: Option<Fan>,
    /// Escape has closed the fan. The keyboard comes back to what opens it, which is no reason to open it again.
    left: bool,
}

/// Themes the user is asked about before they go.
pub struct Removing {
    /// The one whose card it was, or one of its collection.
    of: u32,
    chosen: Vec<u32>,
}

impl Own {
    fn collection(&self) -> Option<&str> {
        self.theme.collection.as_ref().map(|it| it.id.as_str())
    }
}

impl Themes {
    /// The themes of the user, those of one collection together where its first one is.
    pub fn groups(&self) -> Vec<Vec<&Own>> {
        let mut groups: Vec<Vec<&Own>> = Vec::new();
        for own in &self.own {
            let same =
                |it: &&mut Vec<&Own>| own.collection().is_some() && it[0].collection() == own.collection();
            match groups.iter_mut().find(same) {
                Some(group) => group.push(own),
                None => groups.push(vec![own]),
            }
        }
        groups
    }

    /// A theme with all of its collection.
    fn group(&self, id: u32) -> Vec<&Own> {
        self.groups().into_iter().find(|it| it.iter().any(|it| it.id == id)).unwrap_or_default()
    }

    pub fn is_fanned(&self, collection: &str, dark: bool) -> bool {
        self.shown.fan.as_ref().is_some_and(|it| it.0 == collection && it.1 == dark)
    }
}

impl App {
    /// Which theme of a collection its card is about: the one chosen on it last, or the first that is in use.
    pub fn shown_of<'a>(&self, group: &[&'a Own]) -> &'a Own {
        let chosen = group[0].collection().and_then(|it| self.themes.shown.of.get(it));
        let used = |it: &&&Own| [true, false].iter().any(|dark| self.theme_of(*dark) == Choice::Own(it.id));
        let find = |id: &u32| group.iter().find(|it| it.id == *id);
        chosen.and_then(find).or_else(|| group.iter().find(used)).unwrap_or(&group[0])
    }

    /// The first ones for light and dark.
    pub fn choose_collection(&mut self, id: u32) {
        let group = self.themes.group(id);
        let first = |dark| group.iter().find(|it| it.theme.half(dark).is_some()).map(|it| it.id);
        let (halves, shown) = ([false, true].map(|dark| (dark, first(dark))), group.first().map(|it| it.id));
        for (dark, id) in halves {
            if let Some(id) = id {
                self.choose_half(Choice::Own(id), dark);
            }
        }
        self.show_variant(shown);
    }

    pub fn choose_variant(&mut self, id: u32, dark: bool) {
        self.choose_half(Choice::Own(id), dark);
        self.show_variant(Some(id));
    }

    fn show_variant(&mut self, id: Option<u32>) {
        let own = id.and_then(|it| self.themes.find(it));
        if let Some((collection, id)) = own.and_then(|it| Some((it.collection()?.to_owned(), it.id))) {
            self.themes.shown.of.insert(collection, id);
        }
    }

    /// The pointer is on what opens a fan.
    pub fn point_at_variants(&mut self, fan: &Fan) {
        (self.themes.shown.fan, self.themes.shown.left) = (Some(fan.clone()), false);
    }

    /// The keyboard is there.
    pub fn focus_variants(&mut self, fan: &Fan) {
        if !self.themes.shown.left {
            self.themes.shown.fan = Some(fan.clone());
        }
    }

    /// Neither is there any longer, or only `by_key` it is closed.
    pub fn close_variants(&mut self, by_key: bool) {
        (self.themes.shown.fan, self.themes.shown.left) = (None, by_key);
    }

    /// Of several, none is chosen before the user does.
    pub fn ask_to_remove(&mut self, id: u32) {
        let alone = self.themes.group(id).len() < 2;
        self.themes.removing = Some(Removing { of: id, chosen: if alone { vec![id] } else { Vec::new() } });
    }

    fn choose_to_remove(&mut self, id: u32) {
        let Some(removing) = &mut self.themes.removing else { return };
        match removing.chosen.iter().position(|it| *it == id) {
            Some(at) => drop(removing.chosen.remove(at)),
            None => removing.chosen.push(id),
        }
    }

    fn remove_themes(&mut self) {
        let Some(Removing { chosen, .. }) = self.themes.removing.take() else { return };
        self.themes.own.retain(|it| !chosen.contains(&it.id));
        for dark in [true, false] {
            *self.settings.theme.of_mut(dark) = self.theme_of(dark);
        }
        self.themes.draft.take_if(|it| it.of.is_some_and(|it| chosen.contains(&it)));
    }
}

fn keep(app: &mut App) {
    app.themes.removing = None;
}

pub fn dialog(app: &App, removing: &Removing, look: &Look, layer: &mut Vec<El>) {
    let (texts, group) = (look.texts, app.themes.group(removing.of));
    let [first, _, ..] = group[..] else {
        let name = app.themes.name(Choice::Own(removing.of), texts);
        let title = &texts.remove_theme_asked.replace("{}", &name);
        return Confirm {
            key: "delete-theme",
            title,
            why: texts.remove_theme_why,
            lines: Vec::new(),
            cancel: (texts.cancel, keep),
            act: Some((texts.remove_theme, App::remove_themes)),
            harmless: false,
        }
        .show(look, layer);
    };
    let label = first.theme.collection.as_ref().map_or("", |it| &it.label);
    let tiles: Vec<El> =
        group.iter().map(|it| tile(app, it, removing.chosen.contains(&it.id), look)).collect();
    let mut tiles = tiles.into_iter();
    let rows = (0..group.len().div_ceil(2)).map(|at| {
        let mut pair = || tiles.next().unwrap_or_else(el).w(0.0).grow(1.0);
        row().key(format!("row-{at}")).w_full().gap(8.0).child(pair()).child(pair())
    });
    let grid = col().key("variants").w_full().max_h(288.0).gap(8.0).scroll(ScrollSpec::default());
    let cancel = Button::new(texts.cancel).kind(Kind::Outline).build(look, keep).key("cancel");
    let said = match removing.chosen.len() {
        0 => texts.remove_chosen.into(),
        count => texts.remove_chosen_themes.replace("{}", &count.to_string()),
    };
    let remove = Button::new(&said)
        .kind(Kind::Destructive)
        .enabled(!removing.chosen.is_empty())
        .build(look, App::remove_themes)
        .key("act");
    Sheet {
        key: "delete-theme",
        title: &texts.remove_themes_asked.replace("{}", label),
        why: texts.remove_themes_why,
        width: 512.0,
        body: Some(col().child(grid.children(rows))),
        buttons: vec![cancel, remove],
        back: keep,
    }
    .ask(look, layer);
}

/// A theme of a collection that can be chosen, as a tile.
fn tile(app: &App, own: &Own, chosen: bool, look: &Look) -> El {
    let (t, id, name) = (&look.theme.t, own.id, own.called(look.texts));
    let (edge, fill) = if chosen {
        (t.ring, t.accent.alpha(t.accent.a * 0.2))
    } else {
        (t.border.alpha(t.border.a * 0.7), t.muted.alpha(t.muted.a * 0.25))
    };
    let check = Checkbox::new(chosen)
        .label(name.clone())
        .hide_label()
        .on_toggle(move |app: &mut App| app.choose_to_remove(id))
        .build(&look.theme.kit)
        .size(size::TARGET, size::TARGET)
        .center()
        .pin(None, Some(4.0), Some(4.0), None);
    let tile = col()
        .key(id.to_string())
        .min_h(112.0)
        .padding(12.0)
        .gap(8.0)
        .center()
        .radius(size::CONTROL_RADIUS)
        .fill(fill)
        .border(1.0, edge)
        .cursor(Cursor::Pointer)
        .on_press(move |app: &mut App| app.choose_to_remove(id));
    let tile = if chosen { tile } else { tile.hover_fill(t.muted.alpha(t.muted.a * 0.4)) };
    tile.child(small_balls(app, Choice::Own(id), look))
        .child(text(name).font(font::UI_MEDIUM).color(t.foreground).truncate())
        .child(check)
}
