//! How hard the chosen model thinks and what else it can be told, beside the models.

use crucible_kit::Look;
use crucible_theme::{font, icons, size};
use rune::{
    Color, Cursor, El, FocusGroupAxis, IntoPressHandler, ScrollSpec, Tx, col, icon, row, spacer, text,
};
use rune_kit::{Placement, Popover, Switch};

use super::options::{Group, others, reasoning};
use super::window::faint;
use super::{current, short_name};
use crate::app::App;

pub const WIDTH: f32 = 192.0;

pub fn column(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let (reasoning, others) = (reasoning(app), others(app));
    let title = match &reasoning {
        Some(it) => it.title(texts),
        None if others.is_empty() => texts.effort,
        None => texts.options,
    };
    let model = current(app).map(|it| short_name(&it.name).to_owned()).unwrap_or_default();
    // It is as high as the search, so that one line runs through both.
    let head = row().key("head").w_full().px(12.0).pt(9.0).child(
        row()
            .key("line")
            .w_full()
            .h(33.0)
            .pb(6.0)
            .gap(8.0)
            .center_y()
            .border_sides([0.0, 0.0, 1.0, 0.0], faint(t.border, 0.7))
            .child(text(title).key("title").font(font::UI).color(t.muted_foreground))
            .child(spacer())
            .child(text(model).key("model").font(font::SMALL).color(t.muted_foreground).truncate().shrink()),
    );
    let nothing = (reasoning.is_none() && others.is_empty()).then(|| {
        let none = text(texts.no_effort).font(font::UI).color(t.muted_foreground);
        row().key("nothing").w_full().h(32.0).px(8.0).center_y().child(none)
    });
    let active = reasoning.as_ref().map(|it| {
        let chosen = it.chosen(&app.setup());
        it.line_key(it.choices[chosen].as_ref())
    });
    let levels = reasoning.map(|it| levels(app, it, look));
    let line = (levels.is_some() && !others.is_empty())
        .then(|| row().key("line").w_full().py(4.0).child(row().w_full().h(1.0).fill(faint(t.border, 0.7))));
    let others: Vec<El> = others.into_iter().map(|it| other(app, it, look, layer)).collect();
    let list = col()
        .key("choices")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(8.0)
        .pt(11.0)
        .pb(6.0)
        .gap(2.0)
        .scroll(ScrollSpec::default())
        .focus_group()
        .focus_group_axis(FocusGroupAxis::Vertical)
        .focus_group_wrap(false)
        // The arrows only look around, Enter chooses.
        .no_focus_follows();
    let list = match active {
        Some(key) => list.focus_group_active(key),
        None => list,
    };
    col()
        .key("efforts")
        .w(WIDTH)
        .h_full()
        .min_h(0.0)
        .fill(faint(t.muted, 0.4))
        .border_sides([0.0, 0.0, 0.0, 1.0], faint(t.border, 0.7))
        .child(head)
        .child(list.children(nothing).children(levels).children(line).children(others))
}

fn levels(app: &App, group: Group, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let chosen = group.chosen(&app.setup());
    let (extra, title) = (group.extra, group.title(texts));
    let lines = group.choices.iter().cloned().enumerate().map(|(level, id)| {
        let name = group.name(current(app), id.as_deref(), texts);
        let mark = (level == chosen).then(|| icon(&icons::CHECK, 14.0).color(t.foreground).a11y_hidden());
        let said = text(name.clone()).key("name").font(font::UI).color(t.foreground).truncate().shrink();
        let line = line(group.line_key(id.as_ref()), 32.0, look, [said, spacer()].into_iter().chain(mark));
        press(line, move |app: &mut App| app.choose_in(extra, id.clone()))
            .role("radio")
            .label(name)
            .checked(level == chosen)
    });
    col()
        .key(format!("{}-list", group.key()))
        .w_full()
        .gap(2.0)
        .role("radiogroup")
        .label(title)
        .children(lines)
}

/// Where there is only on and off, a switch. The others open their choices beside the window.
fn other(app: &App, group: Group, look: &Look, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let at = group.chosen(&app.setup());
    let (extra, title) = (group.extra, group.title(texts));
    let value = group.name(current(app), group.choices[at].as_deref(), texts);
    let said = col()
        .key("said")
        .min_w(0.0)
        .grow(1.0)
        .child(text(title).key("title").font(font::SMALL).color(t.muted_foreground).truncate())
        .child(text(value.clone()).key("value").font(font::UI).color(t.foreground).truncate());
    let key = group.key();
    if group.choices.len() == 2 && group.choices[1].as_deref() == Some("off") {
        let next = group.choices[1 - at].clone();
        let turned = next.clone();
        let switch = Switch::new(at == 0)
            .key("switch")
            .label(title)
            .hide_label()
            .on_toggle(move |app: &mut App| app.choose_in(extra, turned.clone()))
            .build(&look.theme.kit)
            .focusable(false)
            .min_h(size::TARGET)
            .center_y();
        let line = line(key.into(), 44.0, look, [said, switch]);
        return press(line, move |app: &mut App| app.choose_in(extra, next.clone()))
            .role("switch")
            .label(title)
            .checked(at == 0);
    }
    let open = app.picker.as_ref().is_some_and(|it| it.menu == extra && extra.is_some());
    let arrow = icon(&icons::CHEVRON_RIGHT, 14.0).color(t.muted_foreground).mr(-4.0).a11y_hidden();
    let line = line(key.into(), 44.0, look, [said, arrow]);
    let line = if open { line.fill(t.foreground.alpha(0.09)) } else { line };
    let trigger = press(line, move |app: &mut App, tx: &mut Tx| {
        app.open_options(extra, tx);
    });
    let mut menu = Popover::new(key)
        .trigger(trigger.role("button").label(format!("{title}: {value}")).expanded(open))
        .label(title)
        .open(open)
        .placement(Placement::RightStart)
        .padding(4.0)
        .width(208.0)
        .on_key(App::options_key)
        .on_close(|app: &mut App| app.close_options());
    if open {
        menu = menu.child(
            levels(app, group, look)
                .focus_group()
                .focus_group_axis(FocusGroupAxis::Vertical)
                .no_focus_follows(),
        );
    }
    menu.build(&look.theme.kit, layer)
}

/// Something to press in the column, lit by the pointer as by the keyboard.
fn line(key: String, high: f32, look: &Look, inside: impl IntoIterator<Item = El>) -> El {
    let inside = row()
        .key("in")
        .w_full()
        .h_full()
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(4.0)
        .fill(Color::TRANSPARENT)
        .group_fill(look.theme.t.foreground.alpha(0.09))
        .children(inside);
    row().key(key).w_full().h(high).radius(4.0).child(inside)
}

fn press<M>(line: El, pressed: impl IntoPressHandler<M>) -> El {
    line.hover_group().focusable(true).no_focus_ring().cursor(Cursor::Pointer).on_press(pressed)
}
