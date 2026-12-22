//! The bar that a page of its own size has above it: which device it is, its sides and how it is held. After DevBench,
//! see THIRD_PARTY_NOTICES.md.

use crucible_kit::{Button, Kind, Look, Size as High, well};
use crucible_theme::{font, icons};
use rune::{El, TextEdit, Tx, icon, row, spacer, text};
use rune_kit::{Menu, MenuItem, MenuState, Placement, TextInput};

use super::View;
use super::bar::{lined, sign};
use super::size::{DEVICES, SIDE, Side, Size};
use crate::app::App;

/// How high the bar is.
pub(super) const HIGH: f32 = 38.0;

impl App {
    /// Gives the page a size of its own, or the one of its place again.
    pub(super) fn toggle_devices(&mut self) {
        /// What stays free around the page at first.
        const AROUND: f32 = 10.0;
        let (view, room) = (self.browser.view, self.browser.room);
        let times = view.times();
        let size = view
            .size
            .is_none()
            .then(|| Size::free((room.0 - 2.0 * AROUND) / times, (room.1 - HIGH - AROUND) / times));
        self.view_browser(View { size, ..view });
    }

    fn resize_page(&mut self, size: Size) {
        self.view_browser(View { size: Some(size), ..self.browser.view });
    }

    /// Takes the side that was written, if a page can be that long.
    fn take_side(&mut self) {
        let Some((side, written)) = self.browser.side.take() else { return };
        let (Some(size), Ok(points)) = (self.browser.view.size, written.text.trim().parse()) else { return };
        let was = if side == Side::Width { size.width } else { size.height };
        if points != was
            && let Some(size) = size.with(side, points, self.browser.keeps_shape)
        {
            self.resize_page(size);
        }
    }
}

/// A list of the devices, the free size and, where `fills` is set, the size of the place.
pub struct DeviceMenu {
    pub key: &'static str,
    pub label: &'static str,
    pub chosen: Option<Size>,
    pub fills: bool,
}

impl DeviceMenu {
    pub fn build(
        self,
        trigger: El,
        state: &MenuState,
        open: fn(&mut App) -> &mut MenuState,
        choose: fn(&mut App, Option<Size>),
        look: &Look,
        layer: &mut Vec<El>,
    ) -> El {
        let Self { key, label, chosen, fills } = self;
        let texts = look.texts;
        let line =
            |key: &str, name: &str, on: bool| MenuItem::new(name.to_owned()).key(key.to_owned()).radio(on);
        let placement = if fills { Placement::BottomEnd } else { Placement::BottomStart };
        let mut menu = Menu::new(key)
            .label(label)
            .trigger(trigger)
            .placement(placement)
            .boundary(crate::view::BELOW_BAR)
            .open_state(state, open);
        if fills {
            let fill = line("fill", texts.browser_fill, chosen.is_none());
            menu = menu.item(fill.on_select(move |app: &mut App| choose(app, None)));
        }
        let free = line("free", texts.browser_responsive, chosen.is_some_and(|it| it.device.is_none()));
        let size = chosen.map_or_else(|| Size::free(1280.0, 800.0), |it| Size { device: None, ..it });
        menu = menu
            .item(free.on_select(move |app: &mut App| choose(app, Some(size))))
            .group_label(texts.browser_standard);
        for (at, device) in DEVICES.iter().enumerate() {
            let on = chosen.is_some_and(|it| it.device == Some(at));
            let line = line(&format!("device-{at}"), device.name, on);
            let line = line.shortcut(format!("{} × {}", device.width, device.height));
            menu = menu.item(line.on_select(move |app: &mut App| choose(app, Size::of(at))));
        }
        menu.build(&look.theme.kit, layer)
    }
}

pub fn device_name(size: Size, look: &Look) -> &'static str {
    size.device.and_then(|it| DEVICES.get(it)).map_or(look.texts.browser_responsive, |it| it.name)
}

/// A side of a size, as a number to write. `now` is what stands there, or what is being written.
pub fn side_field(
    name: &str,
    now: &TextEdit,
    wide: f32,
    look: &Look,
    edit: fn(&mut App) -> &mut TextEdit,
    take: fn(&mut App),
) -> El {
    TextInput::new(now)
        .plain()
        .label(name)
        .text_style(font::CODE)
        .height(26.0)
        .width(Some(wide))
        .select_all_on_focus(true)
        .on_edit(edit)
        .on_submit(move |app: &mut App, _: &mut Tx| take(app))
        .on_focus_change(move |app: &mut App, inside, _: &mut Tx| {
            if !inside {
                take(app);
            }
        })
        .build(&look.theme.kit)
}

pub(super) fn devices(app: &App, size: Size, look: &Look, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let browsing = &app.browser;
    let room = browsing.room.0;
    let label = (room >= 560.0).then(|| {
        let words = text(texts.browser_dimensions).font(font::TINY_MEDIUM).color(t.muted_foreground);
        words.key("dimensions").mr(2.0)
    });
    let trigger = row()
        .h(24.0)
        .w(if room >= 440.0 { 144.0 } else { 96.0 })
        .px(8.0)
        .gap(4.0)
        .center_y()
        .radius(crucible_theme::size::CONTROL_RADIUS)
        .hover_fill(t.accent)
        .child(
            text(device_name(size, look))
                .key("name")
                .font(font::SMALL)
                .color(t.foreground)
                .truncate()
                .grow(1.0)
                .min_w(0.0),
        )
        .child(icon(&icons::CHEVRON_DOWN, 12.0).color(t.muted_foreground).a11y_hidden());
    let menu =
        DeviceMenu { key: "browser-device", label: texts.browser_device, chosen: Some(size), fills: false };
    let device = menu.build(
        trigger,
        &browsing.devices,
        |app| &mut app.browser.devices,
        |app, size| app.view_browser(View { size, ..app.browser.view }),
        look,
        layer,
    );
    let side = |side: Side| {
        let (key, name, points) = match side {
            Side::Width => ("width", texts.browser_page_width, size.width),
            Side::Height => ("height", texts.browser_page_height, size.height),
        };
        let written = browsing.side.as_ref().filter(|it| it.0 == side).map(|it| it.1.clone());
        let now = written.unwrap_or_else(|| TextEdit::new(points.to_string()));
        let edit: fn(&mut App) -> &mut TextEdit = match side {
            Side::Width => |app| app.write_side(Side::Width),
            Side::Height => |app| app.write_side(Side::Height),
        };
        let wide = if room >= 360.0 { 56.0 } else { 52.0 };
        let field = side_field(name, &now, wide, look, edit, App::take_side).key(key);
        well(look).key(format!("{key}-well")).child(field)
    };
    let shape = browsing.keeps_shape;
    let (glyph, said) = if shape {
        (&icons::LINK_2, texts.browser_shape_free)
    } else {
        (&icons::UNLINK_2, texts.browser_shape_keep)
    };
    let kind = if shape { Kind::Secondary } else { Kind::Ghost };
    let shape = sign(glyph, said)
        .kind(kind)
        .build(look, |app: &mut App| app.browser.keeps_shape = !app.browser.keeps_shape)
        .key("shape");
    let turn = turn_button(size, High::Xs, look, |app| {
        if let Some(size) = app.browser.view.size {
            app.resize_page(size.turned());
        }
    });
    let close = sign(&icons::X, texts.browser_devices_close).build(look, App::toggle_devices).key("close");
    let bar = row()
        .key("browser-devices")
        .w_full()
        .px(6.0)
        .gap(2.0)
        .center_y()
        .role("toolbar")
        .label(texts.browser_devices_bar)
        .children(label)
        .child(device)
        .child(side(Side::Width))
        .child(text("×").key("times").font(font::SMALL).color(t.muted_foreground).a11y_hidden())
        .child(side(Side::Height))
        .child(shape)
        .child(turn)
        .child(spacer())
        .child(close);
    lined(bar, HIGH, t.border.alpha(t.border.a * 0.7)).key("devices-lined")
}

/// Holds a page of its own size the other way.
pub fn turn_button(size: Size, high: High, look: &Look, turn: fn(&mut App)) -> El {
    let texts = look.texts;
    let said = if size.upright() { texts.browser_landscape } else { texts.browser_portrait };
    Button::sign(&icons::SCREEN_ROTATION, said).size(high).build(look, turn).key("turn")
}

impl App {
    /// The field of a side while something is written there.
    fn write_side(&mut self, side: Side) -> &mut TextEdit {
        let size = self.browser.view.size;
        let points = size.map_or(SIDE.0, |it| if side == Side::Width { it.width } else { it.height });
        let kept = self.browser.side.take().filter(|it| it.0 == side);
        &mut self.browser.side.insert(kept.unwrap_or_else(|| (side, TextEdit::new(points.to_string())))).1
    }
}
