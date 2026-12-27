//! The editor of a theme. It lies over the window like a tool and leaves everything below it usable, so that the
//! colours can be looked at everywhere.

use crucible_kit::{Button, Kind, Look, Size, Sunk};
use crucible_theme::{Role, font, icons, size};
use rune::{
    Color, Cursor, Drag, El, Key, KeyEvent, LiveRegion, Phase, ScrollSpec, TextEdit, Transition, Tx, col,
    icon, row, spacer, text,
};
use rune_kit::headless::Dialog;
use rune_kit::{FieldMetrics, Kit, Switch, TextInput};

use super::draft::{Draft, Place, TWO};
use super::families::{Group, fits, name};
use super::{inspect, mixer};
use crate::app::App;

/// How far it stays from the edges of the window, and what it needs at least once it was resized.
const MARGIN: f32 = 8.0;
const LEAST: (f32, f32) = (280.0, 220.0);
const USUAL: (f32, f32) = (416.0, 672.0);
/// How much of it stays in the window at the bottom.
const HEAD: f32 = 48.0;
/// Around it before it was moved.
const CORNER: f32 = 16.0;
/// Where the keyboard goes when it opens.
pub const NAME: &str = "theme-name";
/// How high its fields are.
const LOW: f32 = 28.0;

impl Place {
    /// How wide it is, and how high it may get.
    fn size(&self, room: (f32, f32)) -> (f32, f32) {
        let within = |it: f32, least: f32, room: f32| it.min(room - 2.0 * MARGIN).max(least);
        match self.size {
            Some((wide, high)) => (within(wide, LEAST.0, room.0), within(high, LEAST.1, room.1)),
            None => (USUAL.0.min(room.0 - 2.0 * CORNER), USUAL.1.min(room.1 - 96.0)),
        }
    }

    /// In the window as it is now, whatever it was when the user moved it.
    fn inside(room: (f32, f32), (x, y): (f32, f32), wide: f32) -> (f32, f32) {
        let most = ((room.0 - wide - MARGIN).max(MARGIN), (room.1 - HEAD).max(MARGIN));
        (x.max(MARGIN).min(most.0), y.max(MARGIN).min(most.1))
    }

    fn moved(&mut self, drag: &Drag, room: (f32, f32)) {
        if drag.phase == Phase::Down {
            self.held = self.drawn;
        }
        let [x, y, wide, _] = self.held;
        self.at = Some(Self::inside(room, (x + drag.dx, y + drag.dy), wide));
    }

    fn resized(&mut self, drag: &Drag, room: (f32, f32)) {
        if drag.phase == Phase::Down {
            self.held = self.drawn;
        }
        let [x, y, wide, high] = self.held;
        // The corner at the top left stays where it is.
        self.at = Some((x, y));
        let to = |now: f32, by: f32, start: f32, least: f32, room: f32| {
            (now + by).min(room - MARGIN - start).max(least)
        };
        self.size = Some((to(wide, drag.dx, x, LEAST.0, room.0), to(high, drag.dy, y, LEAST.1, room.1)));
    }
}

/// `room` is the size of the window.
pub fn panel(app: &App, look: &Look, room: (f32, f32), layer: &mut Vec<El>) {
    let Some(draft) = &app.themes.draft else { return };
    let (t, texts) = (&look.theme.t, look.texts);
    inspect::over(draft, look, layer);
    let place = draft.place;
    let (wide, high) = place.size(room);
    let title = if draft.is_new() { texts.create_theme } else { texts.edit_theme };
    // What opens from the editor lies above it.
    let mut above = Vec::new();
    let mut inside =
        col().key("inside").w_full().max_h(high).min_h(0.0).child(head(draft, title, look, room));
    if !place.small {
        if place.size.is_some() {
            inside = inside.h(high);
        }
        inside = inside.child(body(app, draft, look, &mut above)).child(foot(app, draft, look));
    }
    let inside = inside.clip_rounded(size::CARD_RADIUS).children((!place.small).then(|| grip(look, room)));
    let edge = if look.theme.dark { Color::WHITE.alpha(0.08) } else { t.foreground.alpha(0.10) };
    let surface = col()
        .w(wide)
        .radius(size::CARD_RADIUS)
        .fill(t.background.alpha(look.theme.glass.fill_alpha))
        .backdrop_blur(look.theme.glass.sigma)
        .border(1.0, edge)
        .on_focus_within_change(|app: &mut App, within, _| {
            if let Some(it) = &mut app.themes.draft {
                it.focused = within;
            }
        })
        .on_layout(|app: &mut App, drawn| {
            if let Some(it) = &mut app.themes.draft {
                it.place.drawn = drawn;
            }
        })
        .child(inside);
    let surface = look.theme.kit.elevation.overlay.iter().fold(surface, |it, shade| it.box_shadow(*shade));
    let around = match place.at {
        Some(at) => {
            let (x, y) = Place::inside(room, at, wide);
            col().pl(x).pt(y).items_start()
        }
        None => col().padding(CORNER).justify_end().items_end(),
    };
    let dialog = Dialog::new("theme-editor").open(true).modal(false).content_key("theme-editor").label(title);
    // Escape means the editor only while the keyboard is in it, and else what lies below.
    let picking = draft.inspect.picking;
    let dialog = if picking {
        dialog.on_close(App::pick_from_window)
    } else if draft.focused {
        dialog.on_close(App::close_draft)
    } else {
        dialog
    };
    // While it faded in, what is below it would be seen sharp.
    let [around, surface] = [around, surface].map(|it| it.transition(Transition::none()));
    dialog.layer_box(around).content(surface).build(layer);
    layer.append(&mut above);
}

fn head(draft: &Draft, title: &'static str, look: &Look, room: (f32, f32)) -> El {
    let (t, texts, small) = (&look.theme.t, look.texts, draft.place.small);
    let hint = (!small).then(|| {
        let uses = |role| {
            let count = draft.inspect.uses();
            let said = if count == 1 { texts.color_used_once } else { texts.color_used };
            said.replacen("{color}", name(role, texts), 1).replacen("{count}", &count.to_string(), 1)
        };
        let said = match draft.at {
            _ if draft.inspect.picking => texts.select_element.to_owned(),
            Some(role) => uses(role),
            None => texts.select_color.to_owned(),
        };
        text(said).key("hint").font(font::SMALL).color(t.muted_foreground).truncate().shrink()
    });
    let (glyph, said) = if small {
        (&icons::CHEVRON_UP, texts.expand_editor)
    } else {
        (&icons::CHEVRON_DOWN, texts.minimize_editor)
    };
    let sign = |glyph, said| Button::sign(glyph, said).kind(Kind::Ghost).size(Size::Xs);
    let fold = sign(glyph, said).build(look, |app: &mut App| {
        if let Some(it) = &mut app.themes.draft {
            it.place.small = !it.place.small;
            (it.mixing, it.typed) = (None, None);
        }
    });
    let picking = draft.inspect.picking;
    let (words, said, help) = if picking {
        (texts.cancel, texts.stop_picking, texts.stop_picking_why)
    } else {
        (texts.pick_color, texts.pick_color_named, texts.pick_color_why)
    };
    let pick = Button::new(words).glyph(&icons::MOUSE_POINTER_2).said(said).help(help).size(Size::Xs);
    let pick = pick.kind(if picking { Kind::Secondary } else { Kind::Ghost }).on(picking);
    let pick = pick.build(look, App::pick_from_window);
    let close = sign(&icons::X, texts.close_editor).build(look, App::close_draft);
    row()
        .key("head")
        .w_full()
        .px(12.0)
        .py(8.0)
        .gap(4.0)
        .center_y()
        .cursor(Cursor::Grab)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border.alpha(t.border.a * 0.7))
        .on_drag(move |app: &mut App, drag: &mut Drag, _: &mut Tx| {
            if let Some(it) = &mut app.themes.draft {
                it.place.moved(drag, room);
            }
        })
        .child(
            row()
                .key("title")
                .grow(1.0)
                .min_w(0.0)
                .gap(8.0)
                .center_y()
                .child(text(title).key("words").font(font::UI_MEDIUM).color(t.foreground).role("heading"))
                .children(hint),
        )
        .child(pick.key("pick"))
        .child(fold.key("fold"))
        .child(close.key("close"))
}

fn body(app: &App, draft: &Draft, look: &Look, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let refused = draft.refused.as_ref().map(|it| {
        text(it.clone())
            .key("refused")
            .font(font::UI)
            .color(t.destructive_foreground)
            .wrap()
            .live_region(LiveRegion::Polite)
    });
    let colors = if draft.advanced { all(draft, look, layer) } else { two(draft, look, layer) };
    // It is as high as what is in it, or fills what the user has made of the editor.
    let body = col().key("body").w_full().min_h(0.0);
    let body = if draft.place.size.is_some() { body.grow(1.0) } else { body.shrink() };
    body.py(12.0)
        .pl(12.0)
        // Beside every colour there is a bar to scroll with.
        .pr(if draft.advanced { 12.0 } else { 6.0 })
        .gap(12.0)
        .scroll(ScrollSpec::default())
        .child(named(app, draft, look))
        .children(refused)
        .child(versions(app, draft, look))
        .child(heading(draft, look))
        .child(colors.key(if draft.dark { "dark" } else { "light" }))
        .label(texts.theme_colors)
}

/// For fields that are lower than elsewhere, with this much room beside the words.
pub fn low(look: &Look, room: f32, radius: f32) -> Kit {
    let mut kit = look.theme.kit.clone();
    kit.metrics.field = kit.metrics.field.map(|it| FieldMetrics { padding_x: room, radius, ..it });
    kit
}

/// A name with something twice as wide beside it.
fn beside(look: &Look, words: &'static str, control: El) -> El {
    let words = text(words).font(font::UI_MEDIUM).color(look.theme.t.foreground).truncate();
    row()
        .w_full()
        .gap(12.0)
        .center_y()
        .child(row().w(0.0).grow(1.0).child(words))
        .child(row().key("control").w(0.0).grow(2.0).child(control))
}

fn named(app: &App, draft: &Draft, look: &Look) -> El {
    let texts = look.texts;
    let before = draft.joins(&app.themes.own).map(|it| it.id);
    let field = TextInput::new(&draft.name)
        .label(texts.theme_name)
        .placeholder(if draft.is_new() { texts.theme_name_like } else { texts.theme_name })
        .width(None)
        .on_edit(|app: &mut App| match &mut app.themes.draft {
            Some(it) => &mut it.name,
            None => &mut app.page_search,
        })
        .on_change(move |app: &mut App, _| app.name_draft(before))
        .height(LOW)
        .build(&low(look, 9.0, size::CONTROL_RADIUS))
        .sunk_line(look);
    beside(look, texts.theme_name, field.key(NAME).w_full()).key("name")
}

/// Light and dark. One that cannot be worked on says why.
fn versions(app: &App, draft: &Draft, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let part = |dark: bool| {
        let (on, words) = (draft.dark == dark, if dark { texts.dark } else { texts.light });
        let closed = draft.closed(dark, &app.themes.own, texts);
        let share = |it: Color, share: f32| it.alpha(it.a * share);
        let ink = if on { t.foreground } else { t.muted_foreground };
        let part = row()
            .key(if dark { "dark" } else { "light" })
            .h(24.0)
            .px(10.0)
            .center()
            .radius(size::SMALL_RADIUS)
            .role("radio")
            .label(words)
            .checked(on)
            .focusable(true)
            .focus_ring(2.0, -2.0, look.focus)
            .child(text(words).font(font::SMALL_MEDIUM).color(ink));
        let part = match (on, look.theme.dark) {
            (true, true) => part.fill(share(t.input, 0.72)),
            (true, false) => part.fill(t.background),
            (false, true) => part.hover_fill(share(t.input, 0.32)),
            (false, false) => part.hover_fill(share(t.background, 0.55)),
        };
        match closed {
            Some(why) => part.opacity(size::OFF).aria_disabled(true).help(why),
            None => part.cursor(Cursor::Pointer).on_press(move |app: &mut App| app.show_draft(dark, texts)),
        }
    };
    let parts = row()
        .key("versions")
        .padding(2.0)
        .gap(2.0)
        .radius(size::CONTROL_RADIUS)
        .fill(t.input.alpha(t.input.a * 0.4))
        .role("radiogroup")
        .label(texts.theme_appearance)
        .children([part(false), part(true)]);
    beside(look, texts.appearance_of_theme, parts).key("version")
}

fn heading(draft: &Draft, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let hint = (!draft.advanced)
        .then(|| text(texts.two_colors).key("hint").font(font::SMALL).color(t.muted_foreground).wrap());
    let words = col()
        .w(0.0)
        .grow(1.0)
        .child(text(texts.theme_colors).font(font::UI_MEDIUM).color(t.foreground).role("heading"))
        .children(hint);
    let filter = draft.advanced.then(|| {
        let field = TextInput::new(&draft.filter)
            .label(texts.filter_colors)
            .placeholder(texts.filter_colors)
            .width(None)
            .on_edit(|app: &mut App| match &mut app.themes.draft {
                Some(it) => &mut it.filter,
                None => &mut app.page_search,
            })
            .on_key_preview(|app: &mut App, key: &KeyEvent, _| {
                // Escape empties it first.
                let Some(it) = app.themes.draft.as_mut().filter(|it| !it.filter.text.is_empty()) else {
                    return false;
                };
                let empties = key.key == Key::Escape;
                if empties {
                    it.filter = TextEdit::default();
                    it.filter.focused = true;
                }
                empties
            })
            .height(LOW)
            .build(&low(look, 9.0, size::CONTROL_RADIUS))
            .sunk_line(look);
        row().key("place").w(0.0).grow(1.0).child(field.key("filter").w_full())
    });
    let on = draft.advanced;
    let every = Switch::new(on)
        .label(texts.use_all_colors)
        .hide_label()
        .on_toggle(move |app: &mut App| app.advance_draft(!on))
        .build(&look.theme.kit)
        .min_h(size::TARGET)
        .center_y();
    let every = row()
        .key("every")
        .gap(8.0)
        .center_y()
        .child(text(texts.advanced).font(font::UI_MEDIUM).color(t.foreground))
        .child(every.key("all"));
    let control = row().key("control").w(0.0).grow(2.0).gap(12.0).items_start();
    let control = match filter {
        Some(it) => control.child(it),
        None => control.child(spacer()),
    };
    row().key("heading").w_full().gap(12.0).items_start().child(words).child(control.child(every))
}

fn two(draft: &Draft, look: &Look, layer: &mut Vec<El>) -> El {
    let rows = TWO.map(|it| mixer::line(draft, it, look, layer));
    col().w_full().gap(4.0).children(rows)
}

/// Every colour, by what it is for. The field above leaves those out whose names do not have what is typed.
fn all(draft: &Draft, look: &Look, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let sought = draft.filter.text.trim().to_lowercase();
    let mut groups = Vec::new();
    for group in Group::ALL {
        let fits = |it: &Role| fits(*it, &sought, texts);
        let rows: Vec<_> = group
            .roles()
            .iter()
            .filter(|it| fits(it))
            .map(|it| mixer::line(draft, *it, look, layer))
            .collect();
        if rows.is_empty() {
            continue;
        }
        let title = text(group.name(texts)).font(font::UI_MEDIUM).color(t.foreground).role("heading");
        let rows = col().key("rows").w_full().gap(4.0).children(rows);
        groups.push(col().key(format!("{group:?}")).w_full().gap(8.0).child(title).child(rows));
    }
    if groups.is_empty() {
        let words = text(texts.no_matches).key("nothing").font(font::SMALL).color(t.muted_foreground);
        groups.push(words);
    }
    col().w_full().gap(20.0).children(groups)
}

fn foot(app: &App, draft: &Draft, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let joined = draft.joins(&app.themes.own).map(|it| it.theme.name.clone());
    let merge = |name: &String| texts.merge_into_theme.replace("{}", name);
    let (words, glyph) = match (draft.is_new(), &joined) {
        (true, None) => (texts.create_theme.to_owned(), Some(&icons::PAINTBRUSH)),
        (true, Some(_)) => {
            ((if draft.dark { texts.add_dark } else { texts.add_light }).to_owned(), Some(&icons::PLUS))
        }
        (false, None) => (texts.save_changes.to_owned(), None),
        (false, Some(name)) => (merge(name), None),
    };
    let cancel = Button::new(texts.cancel).kind(Kind::Ghost).size(Size::Sm).build(look, App::close_draft);
    let save = Button::new(&words).kind(Kind::Main).size(Size::Sm);
    let save = glyph.into_iter().fold(save, |it, glyph| it.glyph(glyph));
    let save = save
        .enabled(!draft.name.text.trim().is_empty())
        .build(look, move |app: &mut App| app.save_draft(texts));
    row()
        .key("foot")
        .w_full()
        .px(12.0)
        .py(8.0)
        .gap(8.0)
        .center_y()
        .justify_end()
        .border_sides([1.0, 0.0, 0.0, 0.0], t.border.alpha(t.border.a * 0.7))
        .child(cancel.key("cancel"))
        .child(save.key("save"))
}

/// The corner it is made larger at.
fn grip(look: &Look, room: (f32, f32)) -> El {
    let ink = look.theme.t.muted_foreground;
    row()
        .key("grip")
        .pin(None, None, Some(0.0), Some(0.0))
        .size(20.0, 20.0)
        .padding(4.0)
        .items_end()
        .justify_end()
        .cursor(Cursor::ResizeNwse)
        .a11y_hidden()
        .on_drag(move |app: &mut App, drag: &mut Drag, _: &mut Tx| {
            if let Some(it) = &mut app.themes.draft {
                it.place.resized(drag, room);
            }
        })
        .child(icon(&icons::CORNER, 10.0).color(ink.alpha(ink.a * 0.7)))
}
