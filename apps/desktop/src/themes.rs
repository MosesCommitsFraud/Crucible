//! The themes of the user, and which theme is in use.

use std::path::Path;

use crucible_kit::{Look, Texts};
use crucible_theme::{Both, Colors, Named, Role, Tokens, Tone, font, size};
use rune::{Cursor, El, TextEdit, col, row, text};
use rune_kit::{ColorPicker, ColorPickerLabel, Hsv, Placement, Popover, TextInput};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::app::App;
use crate::confirm::Confirm;
use crate::reason::own;

mod file;

use file::{Fault, Theme};

/// With less room than this the colours of an own theme stand in one column, so that their names stay whole.
const TWO_COLUMNS: f32 = 440.0;
/// No theme is anywhere near as large, in bytes.
const LARGEST: u64 = 256 * 1024;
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
    pub name: TextEdit,
    pub theme: Theme,
}

impl Own {
    pub fn called(&self, texts: &Texts) -> String {
        let name = self.name.text.trim();
        if name.is_empty() { texts.own_theme.into() } else { name.into() }
    }

    /// What its file is called.
    pub fn file_name(&self) -> String {
        format!("{}.json", file::key(&self.name.text))
    }

    /// As the window keeps it.
    fn kept(&self) -> Value {
        let theme = Theme { name: self.name.text.trim().to_owned(), ..self.theme.clone() };
        let mut value = serde_json::to_value(theme.written()).unwrap_or_default();
        value[NUMBER] = self.id.into();
        value
    }
}

/// The colour that is being changed.
pub struct Mixing {
    role: Role,
    /// Whether it belongs to the dark version.
    dark: bool,
    /// Keeps the hue while the colour is grey.
    hsv: Hsv,
    code: TextEdit,
}

#[derive(Default)]
pub struct Themes {
    pub own: Vec<Own>,
    /// What this version cannot read. It is kept for one that can.
    unknown: Vec<Value>,
    /// The one that is being changed.
    editing: Option<u32>,
    mixing: Option<Mixing>,
    /// Why the chosen file is no theme.
    fault: Option<Fault>,
    /// The one it asks about before it goes.
    pub deleting: Option<u32>,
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
        self.own.push(Own { id, name: TextEdit::new(theme.name.clone()), theme });
        id
    }

    pub fn find(&self, id: u32) -> Option<&Own> {
        self.own.iter().find(|it| it.id == id)
    }

    fn edited(&self) -> Option<&Own> {
        self.find(self.editing?)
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

    pub fn fault(&self, texts: &Texts) -> Option<String> {
        self.fault.as_ref().map(|it| it.said(texts))
    }

    /// A theme in one version, if it has it.
    pub fn half(&self, choice: Choice, dark: bool) -> Option<&Colors> {
        match choice {
            Choice::Named(it) => Some(it.colors(dark)),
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

    /// For one version only.
    pub fn choose_half(&mut self, choice: Choice, dark: bool) {
        if self.themes.half(choice, dark).is_some() {
            *self.settings.theme.of_mut(dark) = choice;
        }
        self.themes.fault = None;
    }

    /// A new theme begins as what is seen now.
    pub fn new_theme(&mut self) {
        let halves = Both { dark: Some(self.colors(true)), light: Some(self.colors(false)) };
        self.begin_theme(String::new(), halves);
    }

    pub fn copy_theme(&mut self, choice: Choice, texts: &Texts) {
        let name = texts.copy_of.replace("{}", &self.themes.name(choice, texts));
        let half = |dark| self.themes.half(choice, dark).copied();
        let halves = Both { dark: half(true), light: half(false) };
        self.begin_theme(name, halves);
    }

    fn begin_theme(&mut self, name: String, halves: Both<Option<Colors>>) {
        let (key, dark) = (file::key(&name), halves.dark.is_some());
        let id = self.themes.add(None, Theme { key, name, dark, halves, collection: None, managed: false });
        self.choose_theme(Choice::Own(id));
        self.edit_theme(id);
    }

    pub fn edit_theme(&mut self, id: u32) {
        (self.themes.editing, self.themes.mixing) = (Some(id), None);
    }

    /// One of the user's, with the picker of a colour open.
    #[cfg(debug_assertions)]
    pub fn mixed_theme(&mut self) {
        self.new_theme();
        let Some(own) = self.themes.own.last_mut() else { return };
        own.name = TextEdit::new("Abend");
        self.mix(Role::MutedForeground, true);
    }

    fn delete_theme(&mut self) {
        let Some(id) = self.themes.deleting.take() else { return };
        self.themes.own.retain(|it| it.id != id);
        for dark in [true, false] {
            *self.settings.theme.of_mut(dark) = self.theme_of(dark);
        }
        if self.themes.editing == Some(id) {
            (self.themes.editing, self.themes.mixing) = (None, None);
        }
    }

    fn mix(&mut self, role: Role, dark: bool) {
        let Some(own) = self.themes.edited() else { return };
        let Some(colors) = own.theme.half(dark) else { return };
        let code = colors.get(role).rgb.to_string();
        let hsv = Hsv::from_hex(&code).unwrap_or(Hsv::new(0.0, 0.0, 0.0));
        self.themes.mixing = Some(Mixing { role, dark, hsv, code: TextEdit::new(code) });
    }

    fn mixed(&mut self, hsv: Hsv, dark: bool) {
        let Some(id) = self.themes.editing else { return };
        let Some(mixing) = &mut self.themes.mixing else { return };
        mixing.hsv = hsv;
        let role = mixing.role;
        let Ok(tone) = hsv.hex().parse::<Tone>() else { return };
        if let Some(colors) = self.themes.find_mut(id).and_then(|it| it.theme.halves.of_mut(dark).as_mut()) {
            *colors = colors.with_family(role, tone);
        }
    }

    pub fn import_theme(&mut self, path: &Path) {
        let content = std::fs::metadata(path).and_then(|it| match it.len() {
            ..=LARGEST => std::fs::read(path),
            _ => Ok(Vec::new()),
        });
        match content.map(|it| Theme::read(&String::from_utf8_lossy(&it))) {
            Ok(Ok(theme)) => {
                let id = self.themes.add(None, theme);
                self.choose_theme(Choice::Own(id));
                (self.themes.editing, self.themes.mixing) = (None, None);
            }
            Ok(Err(fault)) => self.themes.fault = Some(fault),
            Err(error) => self.problem = Some(own(&error)),
        }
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

/// Changes the theme that is being edited, in the version that is seen, or the only one it has. `room` is how wide it
/// may get.
pub fn editor(app: &App, look: &Look, room: f32, layer: &mut Vec<El>) -> Option<El> {
    let own = app.themes.edited()?;
    let dark = if own.theme.half(look.theme.dark).is_some() { look.theme.dark } else { !look.theme.dark };
    Some(fields(app, own, look, dark, room >= TWO_COLUMNS, layer))
}

fn fields(app: &App, own: &Own, look: &Look, dark: bool, beside: bool, layer: &mut Vec<El>) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let id = own.id;
    let field = TextInput::new(&own.name)
        .label(texts.theme_name)
        .placeholder(texts.own_theme)
        .width(None)
        .on_edit(move |app: &mut App| match app.themes.own.iter().position(|it| it.id == id) {
            Some(at) => &mut app.themes.own[at].name,
            None => &mut app.list.search,
        })
        .build(&theme.kit)
        .key("name");
    let mut colors: Vec<El> = CHANGED.map(|role| color(app, own, (role, dark), look, layer)).into();
    let right = colors.split_off(colors.len() / 2);
    let half = |key: &str, rows| {
        let half = col().key(key.to_owned()).gap(2.0).children(rows);
        if beside { half.w(0.0).grow(1.0) } else { half.w_full() }
    };
    let halves = [half("left", colors), half("right", right)];
    let colors = if beside {
        row().key("colors").w_full().items_start().gap(12.0).children(halves)
    } else {
        col().key("colors").w_full().gap(2.0).children(halves)
    };
    col()
        .key("editor")
        .w_full()
        .gap(10.0)
        .padding(12.0)
        .child(field)
        .child(
            text(if dark { texts.editing_dark } else { texts.editing_light })
                .key("version")
                .font(font::SMALL)
                .color(theme.muted)
                .wrap(),
        )
        .child(colors)
}

/// The colours that can be changed here. Others follow from them.
const CHANGED: [Role; 8] = [
    Role::Sidebar,
    Role::Canvas,
    Role::Text,
    Role::MutedForeground,
    Role::Border,
    Role::MessageAction,
    Role::MessageSurface,
    Role::Accent,
];

/// One colour with its picker.
fn color(app: &App, own: &Own, (role, dark): (Role, bool), look: &Look, layer: &mut Vec<El>) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let value = own.theme.half(dark).unwrap_or(Named::default().colors(dark)).get(role);
    let name = role_name(role, texts);
    let mixing = app.themes.mixing.as_ref().filter(|it| it.role == role && it.dark == dark);
    let open = mixing.is_some();
    let trigger = row()
        .key("color")
        .w_full()
        .px(8.0)
        .py(6.0)
        .gap(10.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover(theme.raised)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{name} {value}"))
        .focusable(true)
        .child(row().size(28.0, 20.0).radius(5.0).fill(value.color()).border(1.0, theme.muted.alpha(0.5)))
        .child(text(name).font(font::UI).color(theme.text).truncate().grow(1.0).min_w(0.0))
        .child(text(value.to_string()).font(font::CODE).color(theme.muted))
        .on_press(move |app: &mut App| if open { app.themes.mixing = None } else { app.mix(role, dark) });
    let mut popover = Popover::new(format!("mix-{role:?}"))
        .trigger(trigger)
        .label(name)
        .open(open)
        .placement(Placement::BottomStart)
        .boundary(crate::view::BELOW_BAR)
        .padding(12.0)
        .close_on_escape(true)
        .on_close(|app: &mut App| app.themes.mixing = None);
    if let Some(mixing) = mixing {
        let labels = [texts.color_square, texts.color_hue, texts.color_code];
        popover = popover.child(
            ColorPicker::new(mixing.hsv)
                .labels(move |it| match it {
                    ColorPickerLabel::Square => Some(labels[0].into()),
                    ColorPickerLabel::Hue => Some(labels[1].into()),
                    ColorPickerLabel::Hex => Some(labels[2].into()),
                    _ => None,
                })
                .on_change(move |app: &mut App, hsv, _| app.mixed(hsv, dark))
                .hex_field(&mixing.code, |app: &mut App| match &mut app.themes.mixing {
                    Some(mixing) => &mut mixing.code,
                    None => &mut app.list.search,
                })
                .build(&theme.kit),
        );
    }
    col().key(format!("{role:?}")).w_full().child(popover.build(&theme.kit, layer).w_full())
}

fn role_name(role: Role, texts: &Texts) -> &'static str {
    match role {
        Role::Sidebar => texts.role_frame,
        Role::Canvas => texts.role_card,
        Role::Text => texts.role_text,
        Role::MutedForeground => texts.role_muted,
        Role::Border => texts.role_line,
        Role::MessageAction => texts.role_primary,
        Role::MessageSurface => texts.role_message,
        _ => texts.role_accent,
    }
}

pub fn dialog(app: &App, look: &Look, layer: &mut Vec<El>) {
    let Some(id) = app.themes.deleting else { return };
    let texts = look.texts;
    Confirm {
        key: "delete-theme",
        title: &texts.remove_theme_asked.replace("{}", &app.themes.name(Choice::Own(id), texts)),
        why: texts.remove_theme_why,
        lines: Vec::new(),
        cancel: (texts.cancel, |app: &mut App| app.themes.deleting = None),
        act: Some((texts.remove_theme, App::delete_theme)),
        harmless: false,
    }
    .show(look, layer);
}
