//! The picker for the color of an account, beside its name.

use crucible_kit::{Button, Kind, Look, Size, ground};
use crucible_proto::Account;
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, TextStyle, Tx, col, row};
use rune_kit::headless::{ColorPicker, ColorPickerLabel};
use rune_kit::{Placement, Popover, TextInput};

use crate::agents::coloring::{Coloring, color};
use crate::app::App;
use crate::themes::{hues, square};

const WIDE: f32 = 224.0;
const SQUARE: f32 = 144.0;

pub fn button(app: &App, account: &Account, look: &Look, layer: &mut Vec<El>) -> El {
    pick(app, &account.id, &account.name, color(account), look, layer)
}

/// The same for the account `id`, which may not be there yet.
pub fn pick(app: &App, id: &str, name: &str, given: Option<Color>, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let mixing = app.agents.coloring.as_ref().filter(|it| it.account == id);
    let said = if given.is_some() { texts.change_accent } else { texts.add_accent };
    let said = said.replacen("{}", name, 1);
    let (of, id) = (id.to_owned(), id.to_owned());
    let button = Button::sign(&icons::PLUS, &said).kind(Kind::GhostMuted).size(Size::Sm);
    let button = button.build(look, move |app: &mut App| app.toggle_coloring(&id)).key("accent");
    let button = match given.map(|it| mixing.map_or(it, |it| it.hsv.to_color())) {
        // The color itself is all there is to see.
        Some(color) => row()
            .key("accent")
            .size(28.0, 28.0)
            .radius(size::CONTROL_RADIUS)
            .fill(color)
            .cursor(Cursor::Pointer)
            .role("button")
            .label(said.clone())
            .help(said)
            .focusable(true)
            .focus_ring(2.0, 1.0, look.focus)
            .on_press(move |app: &mut App| app.toggle_coloring(&of)),
        None => button,
    };
    if look.fixed.is_some() {
        return super::super::lines::held(look, button);
    }
    let mut popover = Popover::new("accent-picker")
        .trigger(button)
        .label(texts.accent)
        .open(mixing.is_some())
        .placement(Placement::BottomStart)
        .gutter(6.0)
        .width(WIDE + 2.0)
        .padding(0.0)
        .on_close(App::stop_coloring);
    if let Some(mixing) = mixing {
        popover = popover.child(picker(mixing, given.is_some(), look));
    }
    popover.build(&look.theme.kit, layer)
}

fn picker(mixing: &Coloring, given: bool, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let labels = [texts.picker_square.replacen("{}", texts.accent, 1), texts.accent_hue.to_owned()];
    let wired = ColorPicker::new(mixing.hsv)
        .labels(move |it| match it {
            ColorPickerLabel::Square => Some(labels[0].clone()),
            ColorPickerLabel::Hue => Some(labels[1].clone()),
            _ => None,
        })
        .on_change(|app: &mut App, hsv, _| app.mix_account(hsv))
        .on_commit(|app: &mut App, hsv, _| {
            app.mix_account(hsv);
            app.color_account();
        });
    let field = TextInput::new(&mixing.hex)
        .label(texts.accent_hex)
        .width(None)
        .text_style(TextStyle { size: 12.0, ..font::CODE })
        .on_edit(|app: &mut App| match &mut app.agents.coloring {
            Some(it) => &mut it.hex,
            None => &mut app.page_search,
        })
        .on_change(|app: &mut App, _: &mut Tx| app.typed_account_color())
        .on_focus_change(|app: &mut App, focused, _: &mut Tx| {
            if !focused {
                app.settle_account_color();
            }
        })
        .height(28.0)
        .build(&look.theme.kit)
        .key("hex")
        .w_full()
        .radius(size::SMALL_RADIUS)
        .fill(ground(look))
        .border(1.0, t.input);
    let add = (!given).then(|| {
        let add = Button::new(texts.add_accent_now).size(Size::Compact);
        let add = add.build(look, |app: &mut App| {
            app.color_account();
            app.stop_coloring();
        });
        add.key("add").w_full()
    });
    let parts = col()
        .key("parts")
        .w_full()
        .padding(12.0)
        .gap(12.0)
        .child(wired.wire_hue(hues(mixing.hsv, WIDE - 24.0, look)))
        .child(field)
        .children(add);
    let clear = given.then(|| {
        let clear =
            Button::new(texts.clear_accent).glyph(&icons::X).kind(Kind::GhostMuted).size(Size::Compact);
        let clear = clear.build(look, App::clear_color).key("clear").w_full().justify_start();
        let line = t.border.alpha(t.border.a * 0.6);
        row().key("below").w_full().padding(4.0).border_sides([1.0, 0.0, 0.0, 0.0], line).child(clear)
    });
    col()
        .key("picker")
        .w_full()
        .clip_rounded(size::CARD_RADIUS - 1.0)
        .child(wired.wire_plane(square(mixing.hsv, (WIDE, SQUARE), 0.0, look)))
        .child(parts)
        .children(clear)
}
