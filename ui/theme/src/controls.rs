//! How the components of rune-kit look: the sizes, edges and grounds of T3 Code's own, see THIRD_PARTY_NOTICES.md.

use rune::{Color, TextStyle};
use rune_kit::{
    BadgeMetrics, ButtonMetrics, BySize, CheckboxColors, ControlSize, DialogMetrics, FieldMetrics,
    FocusRingMetrics, IconButtonMetrics, KeybindMetrics, Kit, MenuMetrics, PopoverMetrics, PopupBackdrop,
    PopupRowMetrics, SegmentedLook, SegmentedMetrics, SelectMetrics, SwitchLook, SwitchMetrics,
};

use crate::scene::BLUR;
use crate::{LEGIBLE, Tokens, above_all, floating, font, icons, size};

/// What the kit's faintest writing stands on: the card, what opens, and code.
pub(crate) fn faint_grounds(kit: &Kit, code: Color) -> [Color; 4] {
    [kit.c.bg_base, kit.c.surface_raised, kit.c.layer_01, code]
}

/// What lies above the window lets it show through, blurred, and covers `glass` percent of it. Over a picture it is
/// clearer and blurs more.
pub(crate) fn glass(dark: bool, glass: u16, picture: bool) -> PopupBackdrop {
    let share = f32::from(glass.min(100)) / 100.0;
    if picture {
        return PopupBackdrop::frosted(if glass >= 100 { 0.0 } else { BLUR }, clearer(share));
    }
    let blur = match (glass >= 100, dark) {
        (true, _) => 0.0,
        (_, true) => 16.0,
        _ => 12.0,
    };
    PopupBackdrop::frosted(blur, share)
}

/// Half of it is covered where everything else would cover as much as it usually does.
pub(crate) fn clearer(share: f32) -> f32 {
    const USUAL: f32 = 0.8;
    if share <= USUAL { share / USUAL * 0.5 } else { 0.5 + (share - USUAL) / (1.0 - USUAL) * 0.5 }
}

/// A menu covers a little more, so that its lines stay readable.
fn frosted(it: PopupBackdrop) -> PopupBackdrop {
    PopupBackdrop::frosted(it.sigma, 0.18 + 0.82 * it.fill_alpha)
}

/// `floor` is the contrast the faintest writing is held to.
pub(crate) fn shape(kit: &mut Kit, t: &Tokens, dark: bool, backdrop: PopupBackdrop, floor: f32) {
    colours(kit, t, dark, floor);
    kit.ty.ui = font::UI;
    kit.ty.ui_medium = font::UI_MEDIUM;
    kit.ty.ui_compact = font::UI;
    kit.ty.small = font::SMALL;
    kit.ty.small_medium = font::SMALL_MEDIUM;
    kit.ty.body = font::CHAT;
    kit.ty.body_medium = TextStyle { weight: 500.0, ..font::CHAT };
    kit.ty.mono = font::CODE;
    kit.glyph.caret_right = &icons::CHEVRON_RIGHT;
    kit.radius.xs = size::SMALL_RADIUS;
    kit.radius.sm = size::SMALL_RADIUS;
    kit.radius.md = size::CONTROL_RADIUS;
    kit.radius.lg = size::CONTROL_RADIUS;
    kit.radius.xl = size::CARD_RADIUS;
    kit.elevation.floating = floating(dark);
    kit.elevation.md = floating(dark);
    kit.elevation.overlay = above_all(dark);
    kit.elevation.switch_on = Vec::new();
    kit.elevation.switch_off = Vec::new();
    kit.elevation.elements = Vec::new();
    measures(kit, t, dark);
    kit.metrics.popup_backdrop = Some(frosted(backdrop));
}

fn colours(kit: &mut Kit, t: &Tokens, dark: bool, floor: f32) {
    let c = &mut kit.c;
    c.text_base = t.foreground;
    (c.text_muted, c.text_weak, c.icon_muted) = (t.muted_foreground, t.muted_foreground, t.icon_muted);
    (c.surface_raised, c.layer_01, c.surface_float) = (t.popover, t.popover, t.popover);
    (c.border_muted, c.border_weak, c.border_base) = (t.border, t.border, t.border);
    (c.border_strong, c.border_hover) = (t.input, t.input);
    c.border_focus = t.ring;
    c.hover = t.accent;
    c.scrim = t.backdrop;
    // The track of a switch that is off, and its knob: the window's own colour on the main one.
    c.layer_04 = t.input;
    c.knob = if dark { t.muted_foreground } else { t.background };
    c.knob_on = t.background;
    (c.danger.fg, c.danger.icon) = (t.destructive_foreground, t.destructive_foreground);
    // The kit writes what a menu's entry does, a shortcut and the numbers of lines in its faintest colour and
    // holds that to less than text needs. They are read like any other text.
    let grounds = faint_grounds(kit, t.code);
    kit.c.text_faint = rune_kit::legible_on_all(kit.c.text_faint, &grounds, floor.max(LEGIBLE));
}

fn measures(kit: &mut Kit, t: &Tokens, dark: bool) {
    let hair = t.foreground.alpha(0.10);
    let m = |height, padding_x, radius, icon| ButtonMetrics { height, padding_x, radius, icon };
    let (small, usual) = (size::SMALL_RADIUS, size::CONTROL_RADIUS);
    kit.metrics.button = Some(BySize {
        mini: m(20.0, 6.0, small, 12.0),
        small: m(24.0, 8.0, usual, 14.0),
        regular: m(28.0, 10.0, usual, 16.0),
        large: m(32.0, 12.0, usual, 16.0),
        extra_large: m(36.0, 14.0, usual, 16.0),
    });
    let i = |size, radius, icon| IconButtonMetrics { size, radius, icon };
    kit.metrics.icon_button = Some(BySize {
        mini: i(20.0, small, 12.0),
        small: i(24.0, usual, 14.0),
        regular: i(28.0, usual, 16.0),
        large: i(32.0, usual, 16.0),
        extra_large: i(36.0, usual, 16.0),
    });
    let round = |thumb: f32| SwitchMetrics {
        track_width: thumb * 2.0 - 2.0,
        track_height: thumb + 2.0,
        knob_width: thumb - 2.0,
        knob_height: thumb - 2.0,
        inset: 2.0,
    };
    kit.metrics.switch = Some(BySize {
        mini: round(14.0),
        small: round(14.0),
        regular: round(16.0),
        large: round(16.0),
        extra_large: round(20.0),
    });
    kit.metrics.switch_look = Some(SwitchLook {
        sheen: false,
        knob_depth: false,
        track_border: 0.0,
        track_border_off: Color::TRANSPARENT,
        track_border_on: Color::TRANSPARENT,
    });
    kit.metrics.checkbox = Some(CheckboxColors {
        fill: t.primary,
        border: t.primary,
        mark: t.primary_foreground,
        unchecked_fill: Some(if dark { t.input.alpha(t.input.a * 0.32) } else { t.background }),
        unchecked_border: Some(t.input),
        size: 16.0,
        radius: 4.0,
        border_width: 1.0,
    });
    kit.metrics.field = Some(FieldMetrics {
        height: 28.0,
        large_height: 32.0,
        padding_x: 11.0,
        radius: usual,
        focus_width: 3.0,
        focus_offset: -3.0,
    });
    kit.metrics.focus_ring = Some(FocusRingMetrics { width: 2.0, offset: -2.0 });
    kit.metrics.segmented =
        Some(SegmentedMetrics { height: 28.0, padding_x: 10.0, radius: usual, inset: 2.0, gap: 2.0 });
    kit.metrics.segmented_look = Some(segmented(t, dark));
    kit.metrics.keybind = Some(KeybindMetrics {
        height: 20.0,
        padding_x: 4.0,
        radius: small,
        border_width: 0.0,
        border_color: Color::TRANSPARENT,
        label: font::SMALL_MEDIUM,
        fill: Some(t.foreground.alpha(0.07)),
        text_color: Some(t.muted_foreground),
    });
    kit.metrics.badge = Some(BadgeMetrics { height: 18.0, padding_x: 4.0, radius: small, border_width: 0.0 });
    kit.metrics.popup_row =
        Some(PopupRowMetrics { height: 28.0, radius: small, selected_fill: Some(t.foreground.alpha(0.08)) });
    kit.metrics.select = Some(SelectMetrics { chevron: 14.0, chevron_box: 16.0 });
    kit.metrics.menu = Some(MenuMetrics {
        // The edge is drawn on it.
        padding: 5.0,
        separator_above: 4.0,
        separator_below: 4.0,
        standard_inner_border: 0.0,
        border_width: 1.0,
        border_color: Some(hair),
        selected_fill: Some(t.foreground.alpha(0.08)),
        ..MenuMetrics::kit(kit)
    });
    kit.metrics.popover = Some(PopoverMetrics { border_color: Some(hair), ..PopoverMetrics::kit(kit) });
    kit.metrics.dialog = Some(DialogMetrics {
        radius: size::DIALOG_RADIUS,
        padding: 16.0,
        title: Some(font::DIALOG),
        fill: Some(t.background),
        border_width: 1.0,
        border_color: Some(t.border),
        // Like every other button the one that closes a dialog needs 24 points to be hit.
        close_button_size: Some(ControlSize::Regular),
    });
}

/// A choice between a few things in one row: a groove, and the chosen one on it.
pub(crate) fn segmented(t: &Tokens, dark: bool) -> SegmentedLook {
    SegmentedLook {
        track_fill: t.input.alpha(t.input.a * 0.40),
        track_border_width: 0.0,
        track_border_color: Color::TRANSPARENT,
        indicator_fill: if dark { t.input.alpha(t.input.a * 0.72) } else { t.background },
        indicator_border_width: 0.0,
        indicator_border_color: Color::TRANSPARENT,
        active_ink: t.foreground,
        inactive_ink: t.muted_foreground,
        flat: true,
    }
}
