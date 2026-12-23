//! The themes of the user, and which theme is in use.

use std::path::Path;

use crucible_kit::{Look, Texts};
use crucible_theme::{Both, Colors, Named, Tokens};
use rune::{El, FileDialogOptions, Tx};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::app::App;
use crate::reason::own;
use crate::settings::Brightness;

mod adding;
mod collections;
mod draft;
mod families;
mod file;
mod inspect;
mod mixer;
mod names;
mod panel;
pub mod search;
mod vscode;

pub use adding::Adding;
use collections::{Removing, Shown};
use draft::Draft;
use file::Theme;
pub use mixer::{hues, lifted, square};
pub use names::variants;
pub use panel::{NAME, panel};
#[cfg(debug_assertions)]
pub use search::{Extension, Search};
pub use search::{FIELD, Port};

/// Under which a theme that is kept has its number, beside what is in a file.
const NUMBER: &str = "number";

/// The theme of one version of the window: one that comes with Crucible, or one of the user's.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Choice {
    Named(Named),
    Own(u32),
}

impl Default for Choice {
    fn default() -> Self {
        Self::Named(Named::default())
    }
}

/// Offers only files that may hold a theme.
pub fn json() -> FileDialogOptions {
    FileDialogOptions { filters: vec![("JSON".into(), vec!["json".into()])], ..Default::default() }
}

/// The same theme for light and dark.
#[cfg(debug_assertions)]
pub fn both(theme: Named) -> Both<Choice> {
    Both { dark: Choice::Named(theme), light: Choice::Named(theme) }
}

/// Reads the themes for light and dark. Earlier versions had one for both, and one that nobody knows is the first.
pub fn chosen<'de, D: Deserializer<'de>>(from: D) -> Result<Both<Choice>, D::Error> {
    let kept = Value::deserialize(from)?;
    let half = |dark| match &kept {
        Value::Object(halves) => halves.get(dark).cloned(),
        both => Some(both.clone()),
    };
    let known = |dark| half(dark).and_then(|it| serde_json::from_value(it).ok()).unwrap_or_default();
    Ok(Both { dark: known("dark"), light: known("light") })
}

/// A theme of the user's.
#[derive(Clone, Debug)]
pub struct Own {
    /// Means something to this window only.
    pub id: u32,
    pub theme: Theme,
}

impl Own {
    pub fn called(&self, texts: &Texts) -> String {
        // Earlier versions had themes without a name.
        let name = &self.theme.name;
        if name.is_empty() { texts.own_theme.into() } else { name.clone() }
    }

    /// What its file is called.
    pub fn file_name(&self) -> String {
        format!("{}.json", file::key(&self.theme.name))
    }

    /// As the window keeps it.
    fn kept(&self) -> Value {
        let mut value = serde_json::to_value(self.theme.written()).unwrap_or_default();
        value[NUMBER] = self.id.into();
        value
    }
}

#[derive(Default)]
pub struct Themes {
    pub own: Vec<Own>,
    /// What this version cannot read. It is kept for one that can.
    unknown: Vec<Value>,
    /// The one that is being made or changed.
    pub draft: Option<Draft>,
    /// While the user takes up others.
    pub adding: Option<Adding>,
    pub removing: Option<Removing>,
    shown: Shown,
}

impl Themes {
    pub fn read(kept: Vec<Value>) -> Self {
        let mut themes = Self::default();
        for it in kept {
            // Before there were files with a name for each theme its number was its `id`.
            let id = it.get(NUMBER).or(it.get("id")).and_then(Value::as_u64);
            match Theme::of(&it, false) {
                Ok(theme) => drop(themes.add(id.and_then(|it| it.try_into().ok()), theme)),
                Err(_) => themes.unknown.push(it),
            }
        }
        themes
    }

    pub fn kept(&self) -> Vec<Value> {
        self.own.iter().map(Own::kept).chain(self.unknown.iter().cloned()).collect()
    }

    /// Takes a theme up, under a new number if `id` is taken.
    fn add(&mut self, id: Option<u32>, theme: Theme) -> u32 {
        let free = |id: &u32| self.own.iter().all(|it| it.id != *id);
        let next = || self.own.iter().map(|it| it.id).max().map_or(1, |it| it.saturating_add(1));
        let id = id.filter(free).unwrap_or_else(next);
        self.own.push(Own { id, theme });
        id
    }

    /// Whether there is one with this key.
    fn has(&self, key: &str) -> bool {
        self.own.iter().any(|it| it.theme.key == key)
    }

    pub fn find(&self, id: u32) -> Option<&Own> {
        self.own.iter().find(|it| it.id == id)
    }

    fn find_mut(&mut self, id: u32) -> Option<&mut Own> {
        self.own.iter_mut().find(|it| it.id == id)
    }

    pub fn name(&self, choice: Choice, texts: &Texts) -> String {
        match choice {
            Choice::Named(it) => it.name().into(),
            Choice::Own(id) => self.find(id).map(|it| it.called(texts)).unwrap_or_default(),
        }
    }

    /// A theme in one version, if it has it.
    pub fn half(&self, choice: Choice, dark: bool) -> Option<&Colors> {
        match choice {
            Choice::Named(it) => it.has(dark).then(|| it.colors(dark)),
            Choice::Own(id) => self.find(id)?.theme.half(dark),
        }
    }
}

impl App {
    /// The theme in use for dark or light. One that is gone, or has no such version, is the first.
    pub fn theme_of(&self, dark: bool) -> Choice {
        let choice = *self.settings.theme.of(dark);
        self.themes.half(choice, dark).map_or(Choice::default(), |_| choice)
    }

    pub fn colors(&self, dark: bool) -> Colors {
        *self.themes.half(self.theme_of(dark), dark).unwrap_or(Named::default().colors(dark))
    }

    /// What the window is drawn with.
    pub fn tokens(&self, dark: bool) -> Tokens {
        match self.theme_of(dark) {
            Choice::Named(it) => it.tokens(dark),
            Choice::Own(_) => Tokens::of(&self.colors(dark), dark),
        }
    }

    /// For light and dark, or for the one version it has.
    pub fn choose_theme(&mut self, choice: Choice) {
        for dark in [true, false] {
            self.choose_half(choice, dark);
        }
    }

    /// The user picks a theme to look at, for both versions or for one. A window that is always light turns dark for
    /// one that is only dark, and the other way round. One that follows the system goes on doing so.
    pub fn pick_theme(&mut self, choice: Choice, only: Option<bool>, tx: &mut Tx) {
        match only {
            Some(dark) => self.choose_half(choice, dark),
            None => self.choose_theme(choice),
        }
        let has = |dark| only.is_none_or(|it| it == dark) && self.themes.half(choice, dark).is_some();
        let turned = match self.settings.brightness {
            Brightness::Light if !has(false) && has(true) => Brightness::Dark,
            Brightness::Dark if !has(true) && has(false) => Brightness::Light,
            _ => return,
        };
        self.settings.brightness = turned;
        tx.set_color_scheme(self.settings.scheme());
    }

    /// For one version only.
    pub fn choose_half(&mut self, choice: Choice, dark: bool) {
        if self.themes.half(choice, dark).is_some() {
            *self.settings.theme.of_mut(dark) = choice;
        }
    }

    /// After some are gone: no version is drawn with one of them, and none of them is changed any longer.
    fn settle_halves(&mut self) {
        for dark in [true, false] {
            *self.settings.theme.of_mut(dark) = self.theme_of(dark);
        }
        let Themes { own, draft, .. } = &mut self.themes;
        draft.take_if(|it| it.of.is_some_and(|id| own.iter().all(|it| it.id != id)));
    }

    pub fn export_theme(&mut self, id: u32, path: &Path, texts: &Texts) {
        let Some(it) = self.themes.find(id) else { return };
        let name = it.called(texts);
        let theme = Theme { name, ..it.theme.clone() };
        let written = theme.file().map_err(anyhow::Error::from);
        if let Err(error) = written.and_then(|it| Ok(std::fs::write(path, it)?)) {
            self.problem = Some(own(&error));
        }
    }
}

pub fn dialogs(app: &App, look: &Look, wide: f32, layer: &mut Vec<El>) {
    if let Some(it) = &app.themes.adding {
        adding::dialog(app, it, look, wide, layer);
    }
    if let Some(it) = &app.themes.removing {
        collections::dialog(app, it, look, layer);
    }
}
