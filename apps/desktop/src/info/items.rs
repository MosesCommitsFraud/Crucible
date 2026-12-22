//! What the card with the details of a thread shows, as far as the user wants it, and the menu that says so.

use std::collections::BTreeMap;

use crucible_kit::{Look, Texts};
use crucible_theme::icons;
use rune::{El, PointerPress, el};
use rune_kit::{Menu, MenuItem, MenuState, context_menu};
use serde::{Deserialize, Serialize};

use super::Details;
use super::lines::{line, pressed};
use super::order::Order;
use crate::app::App;

/// The names are written down in the settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Item {
    Environment,
    OpenIn,
    Scripts,
    Branch,
    GitActions,
    Changes,
    Servers,
    Lineage,
    Team,
    Tasks,
    Usage,
    Context,
    MachineLoad,
}

impl Item {
    pub const ALL: [Self; 13] = [
        Self::Environment,
        Self::OpenIn,
        Self::Scripts,
        Self::Branch,
        Self::GitActions,
        Self::Changes,
        Self::Servers,
        Self::Lineage,
        Self::Team,
        Self::Tasks,
        Self::Usage,
        Self::Context,
        Self::MachineLoad,
    ];

    fn name(self, texts: &Texts) -> &'static str {
        match self {
            Self::Environment => texts.show_environment,
            Self::OpenIn => texts.open_in_editor,
            Self::Scripts => texts.project_actions,
            Self::Branch => texts.show_branch,
            Self::GitActions => texts.show_git,
            Self::Changes => texts.changes,
            Self::Servers => texts.servers,
            Self::Lineage => texts.lineage,
            Self::Team => texts.show_team,
            Self::Tasks => texts.show_tasks,
            Self::Usage => texts.usage_limits,
            Self::Context => texts.show_context,
            Self::MachineLoad => texts.show_load,
        }
    }

    fn bit(self) -> u16 {
        1 << self as u16
    }

    /// What nobody chose stays this way.
    fn usually(self) -> bool {
        !matches!(self, Self::Team | Self::Tasks | Self::Usage | Self::Context | Self::MachineLoad)
    }
}

/// Only what is not as usual is kept, so that another usual reaches everybody who never chose.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "BTreeMap<Item, bool>", into = "BTreeMap<Item, bool>")]
pub struct Items {
    /// A bit for each that is not as usual.
    other: u16,
}

impl Items {
    pub fn has(self, item: Item) -> bool {
        item.usually() != (self.other & item.bit() != 0)
    }

    pub fn set(&mut self, item: Item, on: bool) {
        self.other &= !item.bit();
        if on != item.usually() {
            self.other |= item.bit();
        }
    }

    pub fn is_usual(&self) -> bool {
        self.other == 0
    }
}

impl From<BTreeMap<Item, bool>> for Items {
    fn from(chosen: BTreeMap<Item, bool>) -> Self {
        let mut items = Self::default();
        chosen.into_iter().for_each(|(item, on)| items.set(item, on));
        items
    }
}

impl From<Items> for BTreeMap<Item, bool> {
    fn from(items: Items) -> Self {
        let chosen = Item::ALL.into_iter().filter(|it| items.other & it.bit() != 0);
        chosen.map(|it| (it, !it.usually())).collect()
    }
}

impl Details {
    pub fn choose(&mut self, at: PointerPress) {
        self.choosing = Some(at);
    }
}

/// `card`, where a press with the other button opens the menu.
pub fn chosen_on(card: El) -> El {
    card.on_secondary_press(|app: &mut App, at, _| app.details.choose(at))
}

/// All there is in a card that shows nothing.
pub fn nothing(look: &Look) -> El {
    let said = look.texts.choose_details;
    pressed(line(&icons::SLIDERS_HORIZONTAL, said, look), said.into(), look)
        .key("choose")
        .on_layout_tx(|app: &mut App, at, tx| {
            app.details.at.set(at);
            tx.live_only();
        })
        .on_press(|app: &mut App| {
            let [x, y, _, high] = app.details.at.get();
            app.details.choose(PointerPress { x, y: y + high });
        })
}

pub fn menu(app: &App, look: &Look, layer: &mut Vec<El>) {
    let Some(at) = app.details.choosing else { return };
    let menu = context_menu("details-items", el(), Some(at))
        .label(look.texts.show_in_details)
        .on_close(|app: &mut App| app.details.choosing = None);
    choices(app, menu, look).build_overlay(&look.theme.kit, layer);
}

/// What can be shown, and the way back to the usual.
pub fn choices(app: &App, menu: Menu, look: &Look) -> Menu {
    let texts = look.texts;
    let menu = Item::ALL.into_iter().fold(menu.group_label(texts.show_in_details), |menu, item| {
        let on = app.settings.details.has(item);
        let choice = MenuItem::new(item.name(texts))
            .key(format!("{item:?}").to_lowercase())
            .checked(on)
            .close_on_select(false);
        menu.item(choice.on_select(move |app: &mut App| app.settings.details.set(item, !on)))
    });
    let usual = MenuItem::new(texts.keys_reset).key("usual").aria_disabled(app.has_usual_details());
    menu.separator().item(usual.on_select(App::reset_details))
}

impl App {
    pub fn has_usual_details(&self) -> bool {
        self.settings.details.is_usual() && self.details.order.is_usual()
    }

    pub fn reset_details(&mut self) {
        self.details.choosing = None;
        self.details.chooser = MenuState::default();
        self.details.order = Order::default();
        self.settings.details = Items::default();
    }
}
