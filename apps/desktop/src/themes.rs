//! Choosing a theme in the settings, and making one's own.

use std::path::Path;

use anyhow::Result;
use crucible_kit::{Look, Texts, button};
use crucible_theme::{Both, Colors, LEGIBLE, Named, Rgb, Role, font, icons, size};
use rune::{Color, Cursor, El, FileDialogOptions, TextEdit, Tx, col, icon, row, spacer, text};
use rune_kit::{ColorPicker, ColorPickerLabel, Hsv, Placement, Popover, TextInput};
use serde::{Deserialize, Serialize};

use crate::app::App;
use crate::confirm::Confirm;
use crate::reason::own;

/// As many tiles stand in a row where there is room for them, and fewer where one would get too narrow to read.
const IN_A_ROW: usize = 6;
const NARROWEST: f32 = 90.0;
const BETWEEN: f32 = 8.0;
/// With less room than this the colours of an own theme stand in one column, so that their names stay whole.
const TWO_COLUMNS: f32 = 440.0;
/// The format of the files. A newer one may mean something else.
const VERSION: u32 = 1;
/// No theme is anywhere near as large, in bytes.
const LARGEST: u64 = 64 * 1024;
const NAME_LENGTH: usize = 40;

/// The theme in use: one that comes with Crucible, or one of the user's.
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

/// A theme of the user's.
#[derive(Clone, Debug)]
pub struct Own {
    pub id: u32,
    pub name: TextEdit,
    pub colors: Both<Colors>,
}

/// How it is written down.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Written {
    /// Missing in a file, since it means something to this window only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    id: Option<u32>,
    version: u32,
    name: String,
    #[serde(flatten)]
    colors: Both<Colors>,
}

impl Own {
    pub fn written(&self) -> Written {
        Written {
            id: Some(self.id),
            version: VERSION,
            name: self.name.text.trim().to_owned(),
            colors: self.colors,
        }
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
    mixing: Option<Mixing>,
    /// Whether the chosen file was no theme.
    unreadable: bool,
    deleting: bool,
}

impl Themes {
    pub fn read(written: Vec<Written>) -> Self {
        let mut themes = Self::default();
        for it in written {
            themes.add(it.id, &it.name, it.colors);
        }
        themes
    }

    /// Takes a theme up, under a new id if `id` is taken.
    fn add(&mut self, id: Option<u32>, name: &str, colors: Both<Colors>) -> u32 {
        let free = |id: &u32| self.own.iter().all(|it| it.id != *id);
        let next = || self.own.iter().map(|it| it.id).max().map_or(1, |it| it.saturating_add(1));
        let id = id.filter(free).unwrap_or_else(next);
        let name: String = name.trim().chars().filter(|it| !it.is_control()).take(NAME_LENGTH).collect();
        self.own.push(Own { id, name: TextEdit::new(name), colors });
        id
    }

    fn find(&mut self, id: u32) -> Option<&mut Own> {
        self.own.iter_mut().find(|it| it.id == id)
    }
}

impl App {
    /// The colours of the theme in use. One that is gone is the first.
    pub fn colors(&self, dark: bool) -> Colors {
        match self.settings.theme {
            Choice::Named(it) => *it.colors(dark),
            Choice::Own(id) => self
                .themes
                .own
                .iter()
                .find(|it| it.id == id)
                .map_or(*Named::default().colors(dark), |it| *it.colors.of(dark)),
        }
    }

    fn own_theme(&self) -> Option<&Own> {
        let Choice::Own(id) = self.settings.theme else { return None };
        self.themes.own.iter().find(|it| it.id == id)
    }

    fn choose_theme(&mut self, theme: Choice) {
        self.settings.theme = theme;
        (self.themes.mixing, self.themes.unreadable) = (None, false);
    }

    /// A new theme begins as what is seen now.
    fn new_theme(&mut self) {
        let colors = Both { dark: self.colors(true), light: self.colors(false) };
        let id = self.themes.add(None, "", colors);
        self.choose_theme(Choice::Own(id));
    }

    /// One with a colour that can hardly be read, and its picker open.
    #[cfg(debug_assertions)]
    pub fn weak_theme(&mut self) {
        self.new_theme();
        let Some(own) = self.themes.own.last_mut() else { return };
        own.name = TextEdit::new("Abend");
        for dark in [true, false] {
            let colors = own.colors.of_mut(dark);
            colors.muted = colors.line;
        }
        self.mix(Role::Muted, true);
    }

    fn delete_theme(&mut self) {
        if let Choice::Own(id) = self.settings.theme {
            self.themes.own.retain(|it| it.id != id);
            self.choose_theme(Choice::default());
        }
        self.themes.deleting = false;
    }

    /// Sets one colour of the own theme in use, in its dark or light version.
    fn set_own_color(&mut self, role: Role, dark: bool, color: Rgb) {
        let Choice::Own(id) = self.settings.theme else { return };
        if let Some(own) = self.themes.find(id) {
            own.colors.of_mut(dark).set(role, color);
        }
        if self.themes.mixing.as_ref().is_some_and(|it| it.role == role && it.dark == dark) {
            self.mix(role, dark);
        }
    }

    /// The main action of the own theme in use takes the tone `hue`, in its dark and in its light version.
    fn set_accent(&mut self, hue: f32) {
        let Choice::Own(id) = self.settings.theme else { return };
        if let Some(own) = self.themes.find(id) {
            for dark in [true, false] {
                let colors = own.colors.of_mut(dark);
                *colors = colors.with_accent(hue);
            }
        }
        if let Some(mixing) =
            self.themes.mixing.as_ref().filter(|it| matches!(it.role, Role::Primary | Role::OnPrimary))
        {
            self.mix(mixing.role, mixing.dark);
        }
    }

    fn mix(&mut self, role: Role, dark: bool) {
        let code = self.colors(dark).get(role).to_string();
        let hsv = Hsv::from_hex(&code).unwrap_or(Hsv::new(0.0, 0.0, 0.0));
        self.themes.mixing = Some(Mixing { role, dark, hsv, code: TextEdit::new(code) });
    }

    fn mixed(&mut self, hsv: Hsv, dark: bool) {
        let Choice::Own(id) = self.settings.theme else { return };
        let Some(mixing) = &mut self.themes.mixing else { return };
        mixing.hsv = hsv;
        let role = mixing.role;
        if let (Some(theme), Ok(color)) = (self.themes.find(id), hsv.hex().parse()) {
            theme.colors.of_mut(dark).set(role, color);
        }
    }

    pub fn import_theme(&mut self, path: &Path) {
        match read(path) {
            Ok(Some(it)) => {
                let id = self.themes.add(None, &it.name, it.colors);
                self.choose_theme(Choice::Own(id));
            }
            Ok(None) => self.themes.unreadable = true,
            Err(error) => self.problem = Some(own(&error)),
        }
    }

    pub fn export_theme(&mut self, path: &Path) {
        let Some(theme) = self.own_theme() else { return };
        let file = Written { id: None, ..theme.written() };
        let written = serde_json::to_string_pretty(&file)
            .map_err(anyhow::Error::from)
            .and_then(|it| Ok(std::fs::write(path, it + "\n")?));
        if let Err(error) = written {
            self.problem = Some(own(&error));
        }
    }
}

/// The theme in a file, or `None` if it holds none that this version knows.
fn read(path: &Path) -> Result<Option<Written>> {
    if std::fs::metadata(path)?.len() > LARGEST {
        return Ok(None);
    }
    let file: Option<Written> = serde_json::from_slice(&std::fs::read(path)?).ok();
    Ok(file.filter(|it| it.version == VERSION))
}

fn name(own: &Own, texts: &Texts) -> String {
    let name = own.name.text.trim();
    if name.is_empty() { texts.own_theme.into() } else { name.into() }
}

/// `room` is how wide the tiles may get together.
pub fn section(app: &App, look: &Look, room: f32, layer: &mut Vec<El>) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let in_a_row = (((room + BETWEEN) / (NARROWEST + BETWEEN)) as usize).clamp(2, IN_A_ROW);
    let named = Named::ALL.map(|it| {
        let name = if it == Named::Monochrome { texts.monochrome.into() } else { format!("{it:?}") };
        (Choice::Named(it), name, *it.colors(theme.dark))
    });
    let mine =
        app.themes.own.iter().map(|it| (Choice::Own(it.id), name(it, texts), *it.colors.of(theme.dark)));
    let mut tiles: Vec<El> = named
        .into_iter()
        .chain(mine)
        .map(|(choice, name, colors)| {
            tile(name, &colors, app.settings.theme == choice, look)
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
    let editor = app.own_theme().map(|it| editor(app, it, look, room >= TWO_COLUMNS, layer));
    let unreadable = app.themes.unreadable.then(|| {
        text(texts.theme_unreadable)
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
            app.own_theme()
                .map(|it| {
                    let file_name = Some(format!("{}.json", file_name(&name(it, texts))));
                    button(look, texts.export, false, true, move |_: &mut App, tx: &mut Tx| {
                        let options = FileDialogOptions { file_name: file_name.clone(), ..file() };
                        tx.save_file(options, |app: &mut App, chosen, _| match chosen {
                            Ok(Some(path)) => app.export_theme(&path),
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
            app.own_theme()
                .map(|_| {
                    button(look, texts.delete, false, true, |app: &mut App| app.themes.deleting = true)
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
    let bar = |width: f32, color: Rgb| row().w(width).h(4.0).radius(2.0).fill(color.color());
    let card = col()
        .grow(1.0)
        .h_full()
        .radius(5.0)
        .fill(p.card.color())
        .border(1.0, p.line.color())
        .padding(8.0)
        .gap(6.0)
        .child(bar(38.0, p.text))
        .child(bar(52.0, p.muted))
        .child(spacer())
        .child(row().w_full().child(spacer()).child(bar(22.0, p.primary).h(10.0).radius(3.0)));
    let window = row()
        .w_full()
        .h(72.0)
        .radius(size::CONTROL_RADIUS)
        .fill(p.frame.color())
        .py(5.0)
        .pl(8.0)
        .pr(5.0)
        .gap(7.0)
        .child(col().pt(6.0).gap(6.0).child(bar(16.0, p.text)).child(bar(13.0, p.frame_muted)))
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
    let mut colors: Vec<El> = Role::ALL.map(|role| color(app, own, role, look, layer)).into();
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
        .child(accents(own, look))
        .child(colors)
}

/// Tones in OKLCH that the main action can take: red, orange, yellow, green, teal, blue, violet and pink.
const TONES: [f32; 8] = [25.0, 55.0, 95.0, 145.0, 195.0, 260.0, 300.0, 350.0];

/// The tones, each as the main action would look in it. One press sets it for dark and light.
fn accents(own: &Own, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let colors = own.colors.of(theme.dark);
    let now = colors.primary.lch()[2];
    let tone = |(at, hue): (usize, f32)| {
        let accented = colors.with_accent(hue);
        let off = (now - hue).abs().min(360.0 - (now - hue).abs());
        let chosen = accented.primary == colors.primary || (off < 1.0 && colors.primary.lch()[1] > 0.02);
        let face = row()
            .key(format!("tone-{at}"))
            .size(size::TARGET, size::TARGET)
            .justify_center()
            .center_y()
            .radius(size::TARGET / 2.0)
            .cursor(Cursor::Pointer)
            .role("radio")
            .label(format!("{} {}", texts.accent_tone, at + 1))
            .a11y_selected(chosen)
            .focusable(true)
            .hover_fill(theme.raised)
            .child(
                row()
                    .size(20.0, 20.0)
                    .radius(10.0)
                    .fill(accented.primary.color())
                    .justify_center()
                    .center_y()
                    .children(chosen.then(|| icon(&icons::CHECK, 12.0).color(accented.on_primary.color()))),
            )
            .on_press(move |app: &mut App| app.set_accent(hue));
        face.help(accented.primary.to_string())
    };
    col()
        .key("accents")
        .w_full()
        .gap(4.0)
        .child(text(texts.accent_tone).font(font::UI_MEDIUM).color(theme.text))
        .child(text(texts.accent_tone_detail).font(font::SMALL).color(theme.muted).wrap())
        .child(row().key("tones").gap(2.0).flex_wrap().children(TONES.into_iter().enumerate().map(tone)))
}

/// One colour with its picker, and whether it can be read.
fn color(app: &App, own: &Own, role: Role, look: &Look, layer: &mut Vec<El>) -> El {
    let (theme, texts, dark) = (&look.theme, look.texts, look.theme.dark);
    let colors = own.colors.of(dark);
    let (value, name) = (colors.get(role), role_name(role, texts));
    let mixing = app.themes.mixing.as_ref().filter(|it| it.role == role && it.dark == dark);
    let open = mixing.is_some();
    let better = colors.legible(role);
    let weak = colors.contrast(role).filter(|it| *it < LEGIBLE).map(|it| {
        // Rounded down, so that it never says what would be enough.
        let said = format!("{:.1} : 1", (it * 10.0).floor() / 10.0).replace('.', texts.decimal_point);
        row()
            .key("weak")
            .w_full()
            .gap(4.0)
            .center_y()
            .child(icon(&icons::ALERT_TRIANGLE, 12.0).color(theme.attention).a11y_hidden())
            .child(
                text(format!("{} {said}", texts.low_contrast))
                    .font(font::SMALL)
                    .color(theme.attention)
                    .truncate()
                    .shrink(),
            )
    });
    // Beside the colour, as one button cannot hold another.
    let fix = better.map(|color| {
        button(look, texts.make_legible, false, true, move |app: &mut App| {
            app.set_own_color(role, dark, color)
        })
        .key("legible")
    });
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
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(text(name).font(font::UI).color(theme.text).truncate())
                .children(weak),
        )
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
    // Under the warning, in line with the name, so that the warning keeps its room.
    let fix = fix.map(|it| row().key("fix").w_full().pl(46.0).pb(4.0).child(it));
    col().key(format!("{role:?}")).w_full().child(popover.build(&theme.kit, layer).w_full()).children(fix)
}

fn role_name(role: Role, texts: &Texts) -> &'static str {
    match role {
        Role::Frame => texts.role_frame,
        Role::Card => texts.role_card,
        Role::Text => texts.role_text,
        Role::Muted => texts.role_muted,
        Role::FrameMuted => texts.role_frame_muted,
        Role::Line => texts.role_line,
        Role::Primary => texts.role_primary,
        Role::OnPrimary => texts.role_on_primary,
    }
}

pub fn dialog(app: &App, look: &Look, layer: &mut Vec<El>) {
    let Some(theme) = app.own_theme().filter(|_| app.themes.deleting) else { return };
    let texts = look.texts;
    Confirm {
        key: "delete-theme",
        title: &name(theme, texts),
        why: texts.theme_lost,
        lines: Vec::new(),
        cancel: (texts.cancel, |app: &mut App| app.themes.deleting = false),
        act: Some((texts.delete, App::delete_theme)),
        harmless: false,
    }
    .show(look, layer);
}
