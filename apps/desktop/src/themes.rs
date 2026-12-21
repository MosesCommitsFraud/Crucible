//! The themes of the user, and which theme is in use.

use std::path::Path;

use crucible_kit::{Look, Texts, button};
use crucible_theme::{Both, Colors, Named, Role, Tokens, Tone, font, size};
use rune::{Color, Cursor, El, FileDialogOptions, TextEdit, Tx, col, row, spacer, text};
use rune_kit::{ColorPicker, ColorPickerLabel, Hsv, Placement, Popover, TextInput};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::app::App;
use crate::confirm::Confirm;
use crate::reason::own;

mod file;

use file::{Fault, Theme};

/// As many tiles stand in a row where there is room for them, and fewer where one would get too narrow to read.
const IN_A_ROW: usize = 6;
const NARROWEST: f32 = 90.0;
const BETWEEN: f32 = 8.0;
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
    mixing: Option<Mixing>,
    /// Why the chosen file is no theme.
    fault: Option<Fault>,
    /// The one it asks about before it goes.
    deleting: Option<u32>,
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

    fn find_mut(&mut self, id: u32) -> Option<&mut Own> {
        self.own.iter_mut().find(|it| it.id == id)
    }

    fn half(&self, choice: Choice, dark: bool) -> Option<&Colors> {
        match choice {
            Choice::Named(it) => Some(it.colors(dark)),
            Choice::Own(id) => self.find(id)?.theme.half(dark),
        }
    }
}

impl App {
    /// The theme in use for dark or light. One that is gone, or has no such version, is the first.
    fn theme_of(&self, dark: bool) -> Choice {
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

    fn own_theme(&self, dark: bool) -> Option<&Own> {
        let Choice::Own(id) = self.theme_of(dark) else { return None };
        self.themes.find(id)
    }

    /// For light and dark, or for the one version it has.
    fn choose_theme(&mut self, choice: Choice) {
        for dark in [true, false] {
            if self.themes.half(choice, dark).is_some() {
                *self.settings.theme.of_mut(dark) = choice;
            }
        }
        (self.themes.mixing, self.themes.fault) = (None, None);
    }

    /// A new theme begins as what is seen now.
    fn new_theme(&mut self) {
        let halves = Both { dark: Some(self.colors(true)), light: Some(self.colors(false)) };
        let theme = Theme {
            key: file::key(""),
            name: String::new(),
            dark: true,
            halves,
            collection: None,
            managed: false,
        };
        let id = self.themes.add(None, theme);
        self.choose_theme(Choice::Own(id));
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
        self.themes.mixing = None;
    }

    fn mix(&mut self, role: Role, dark: bool) {
        let code = self.colors(dark).get(role).rgb.to_string();
        let hsv = Hsv::from_hex(&code).unwrap_or(Hsv::new(0.0, 0.0, 0.0));
        self.themes.mixing = Some(Mixing { role, dark, hsv, code: TextEdit::new(code) });
    }

    fn mixed(&mut self, hsv: Hsv, dark: bool) {
        let Choice::Own(id) = self.theme_of(dark) else { return };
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
            }
            Ok(Err(fault)) => self.themes.fault = Some(fault),
            Err(error) => self.problem = Some(own(&error)),
        }
    }

    pub fn export_theme(&mut self, id: u32, path: &Path) {
        let Some(it) = self.themes.find(id) else { return };
        let name = name(it, self.settings.texts(None));
        let theme = Theme { name, ..it.theme.clone() };
        let written = theme.file().map_err(anyhow::Error::from);
        if let Err(error) = written.and_then(|it| Ok(std::fs::write(path, it)?)) {
            self.problem = Some(own(&error));
        }
    }
}

fn name(own: &Own, texts: &Texts) -> String {
    let name = own.name.text.trim();
    if name.is_empty() { texts.own_theme.into() } else { name.into() }
}

/// `room` is how wide the tiles may get together.
pub fn section(app: &App, look: &Look, room: f32, layer: &mut Vec<El>) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let (now, mine_now) = (app.theme_of(theme.dark), app.own_theme(theme.dark));
    let in_a_row = (((room + BETWEEN) / (NARROWEST + BETWEEN)) as usize).clamp(2, IN_A_ROW);
    let named = Named::ALL.map(|it| (Choice::Named(it), it.name().to_owned()));
    let mine = app.themes.own.iter().map(|it| (Choice::Own(it.id), name(it, texts)));
    let mut tiles: Vec<El> = named
        .into_iter()
        .chain(mine)
        .map(|(choice, name)| {
            // One without this version is shown in the other.
            let colors = app.themes.half(choice, theme.dark).or(app.themes.half(choice, !theme.dark));
            tile(name, colors.unwrap_or(Named::default().colors(theme.dark)), now == choice, look)
                .key(match choice {
                    Choice::Named(it) => format!("{it:?}"),
                    Choice::Own(id) => id.to_string(),
                })
                .on_press(move |app: &mut App| app.choose_theme(choice))
        })
        .collect();
    let mut rows = Vec::new();
    while !tiles.is_empty() {
        let rest = tiles.split_off(tiles.len().min(in_a_row));
        let gaps = in_a_row - tiles.len();
        rows.push(
            row()
                .key(format!("row-{}", rows.len()))
                .w_full()
                .gap(BETWEEN)
                .children(tiles)
                .children((0..gaps).map(|_| row().w(0.0).grow(1.0))),
        );
        tiles = rest;
    }
    let border = |it: El| it.border(1.0, theme.line);
    let editor = mine_now.map(|it| editor(app, it, look, room >= TWO_COLUMNS, layer));
    let unreadable = app.themes.fault.as_ref().map(|it| {
        text(it.said(texts))
            .key("unreadable")
            .font(font::SMALL)
            .color(theme.error)
            .wrap()
            .live_region(rune::LiveRegion::Polite)
    });
    let file = || FileDialogOptions::default().filter("Crucible", &["json"]);
    let buttons = row()
        .key("buttons")
        .w_full()
        .flex_wrap()
        .gap(8.0)
        .child(border(button(look, texts.new_theme, false, true, App::new_theme).key("new")))
        .child(border(
            button(look, texts.import, false, true, move |_: &mut App, tx: &mut Tx| {
                tx.open_file(file(), |app: &mut App, chosen, _| match chosen {
                    Ok(Some(path)) => app.import_theme(&path),
                    Ok(None) => {}
                    Err(error) => app.problem = Some(own(&error)),
                });
            })
            .key("import"),
        ))
        .children(
            mine_now
                .map(|it| {
                    let id = it.id;
                    let file_name = Some(format!("{}.json", file_name(&name(it, texts))));
                    button(look, texts.export, false, true, move |_: &mut App, tx: &mut Tx| {
                        let options = FileDialogOptions { file_name: file_name.clone(), ..file() };
                        tx.save_file(options, move |app: &mut App, chosen, _| match chosen {
                            Ok(Some(path)) => app.export_theme(id, &path),
                            Ok(None) => {}
                            Err(error) => app.problem = Some(own(&error)),
                        });
                    })
                    .key("export")
                })
                .map(border),
        )
        .child(spacer())
        .children(
            mine_now
                .map(|it| {
                    let id = it.id;
                    button(look, texts.delete, false, true, move |app: &mut App| {
                        app.themes.deleting = Some(id)
                    })
                    .key("delete")
                })
                .map(border),
        );
    col()
        .key("theme")
        .w_full()
        .padding(14.0)
        .gap(12.0)
        .child(col().key("tiles").w_full().gap(10.0).role("radiogroup").label(texts.theme).children(rows))
        .children(editor)
        .children(unreadable)
        .child(buttons)
}

/// A name without what a system does not allow in one of a file.
fn file_name(name: &str) -> String {
    name.chars().map(|it| if it.is_alphanumeric() || "-_ ".contains(it) { it } else { '-' }).collect()
}

/// A theme as a small window in its own colours.
fn tile(name: String, p: &Colors, chosen: bool, look: &Look) -> El {
    let theme = &look.theme;
    let ink = |role: Role| p.get(role).color();
    let bar = |width: f32, role: Role| row().w(width).h(4.0).radius(2.0).fill(ink(role));
    let card = col()
        .grow(1.0)
        .h_full()
        .radius(5.0)
        .fill(ink(Role::Canvas))
        .border(1.0, ink(Role::Border))
        .padding(8.0)
        .gap(6.0)
        .child(bar(38.0, Role::Text))
        .child(bar(52.0, Role::MutedForeground))
        .child(spacer())
        .child(row().w_full().child(spacer()).child(bar(22.0, Role::MessageAction).h(10.0).radius(3.0)));
    let window = row()
        .w_full()
        .h(72.0)
        .radius(size::CONTROL_RADIUS)
        .fill(ink(Role::Sidebar))
        .py(5.0)
        .pl(8.0)
        .pr(5.0)
        .gap(7.0)
        .child(
            col()
                .pt(6.0)
                .gap(6.0)
                .child(bar(16.0, Role::SidebarForeground))
                .child(bar(13.0, Role::SidebarMutedForeground)),
        )
        .child(card);
    let (font, color) = if chosen { (font::UI_MEDIUM, theme.text) } else { (font::UI, theme.muted) };
    col()
        .w(0.0)
        .grow(1.0)
        .gap(6.0)
        .role("radio")
        .label(&name)
        .checked(chosen)
        .focusable(true)
        .cursor(Cursor::Pointer)
        .child(
            // The ring keeps its room, so that nothing moves.
            row()
                .w_full()
                .padding(3.0)
                .radius(size::CONTROL_RADIUS + 3.0)
                .border(1.5, if chosen { theme.text } else { Color::TRANSPARENT })
                .child(window),
        )
        .child(row().w_full().justify_center().child(text(name).font(font).color(color).truncate().shrink()))
}

fn editor(app: &App, own: &Own, look: &Look, beside: bool, layer: &mut Vec<El>) -> El {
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
    let mut colors: Vec<El> = CHANGED.map(|role| color(app, own, role, look, layer)).into();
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
        .radius(size::CARD_RADIUS)
        .fill(theme.code)
        .border(1.0, theme.line)
        .child(field)
        .child(
            text(if theme.dark { texts.editing_dark } else { texts.editing_light })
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
fn color(app: &App, own: &Own, role: Role, look: &Look, layer: &mut Vec<El>) -> El {
    let (theme, texts, dark) = (&look.theme, look.texts, look.theme.dark);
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
    let Some(theme) = app.themes.deleting.and_then(|it| app.themes.find(it)) else { return };
    let texts = look.texts;
    Confirm {
        key: "delete-theme",
        title: &name(theme, texts),
        why: texts.theme_lost,
        lines: Vec::new(),
        cancel: (texts.cancel, |app: &mut App| app.themes.deleting = None),
        act: Some((texts.delete, App::delete_theme)),
        harmless: false,
    }
    .show(look, layer);
}
