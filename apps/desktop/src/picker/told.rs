//! What the chosen model can be told, in a menu of its own: how hard it thinks, how fast it answers and what else it
//! offers.

use crucible_kit::Look;
use crucible_theme::{font, icons};
use rune::{Color, Cursor, El, FocusGroupAxis, ScrollSpec, col, icon, row, spacer, text};

use super::options::{Group, everything};
use super::window::faint;
use super::{current, title};
use crate::app::App;

pub const WIDTH: f32 = 224.0;
/// More than that scrolls.
const HEIGHT: f32 = 420.0;

pub fn told(app: &App, look: &Look) -> El {
    let t = &look.theme.t;
    let groups = everything(app);
    let active = groups.first().map(|it| it.line_key(it.choices[it.chosen(&app.setup())].as_ref()));
    let parts = groups.into_iter().enumerate().flat_map(|(at, it)| {
        let line = row().key(format!("line-{at}")).w_full().py(4.0);
        let line = (at > 0).then(|| line.child(row().w_full().h(1.0).fill(faint(t.border, 0.7))));
        line.into_iter().chain([choices(app, it, look)])
    });
    let list = col()
        .key("choices")
        .w_full()
        .max_h(HEIGHT)
        .min_h(0.0)
        .shrink()
        .padding(4.0)
        .scroll(ScrollSpec::default())
        .focus_group()
        .focus_group_axis(FocusGroupAxis::Vertical)
        .focus_group_wrap(false)
        // The arrows only look around, Enter chooses.
        .no_focus_follows()
        .children(parts);
    let list = if let Some(key) = active { list.focus_group_active(key) } else { list };
    col().key("told").w_full().min_h(0.0).shrink().child(list)
}

fn choices(app: &App, group: Group, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let chosen = group.chosen(&app.setup());
    let (extra, said) = (group.extra, group.title(texts));
    let lines = group.choices.iter().cloned().enumerate().map(|(at, id)| {
        let name = group.name(current(app), id.as_deref(), texts);
        let mark = (at == chosen).then(|| icon(&icons::CHECK, 14.0).color(t.foreground).a11y_hidden());
        row()
            .key(group.line_key(id.as_ref()))
            .w_full()
            .h(28.0)
            .px(8.0)
            .gap(8.0)
            .center_y()
            .radius(4.0)
            .fill(Color::TRANSPARENT)
            .hover(t.foreground.alpha(0.09))
            .cursor(Cursor::Pointer)
            .role("menuitemradio")
            .label(name.clone())
            .checked(at == chosen)
            .focusable(true)
            .no_focus_ring()
            .focus_highlight(t.foreground.alpha(0.09))
            .child(text(name).key("name").font(font::UI).color(t.foreground).truncate().shrink())
            .child(spacer())
            .children(mark)
            .on_press(move |app: &mut App| app.choose_in(extra, id.clone()))
    });
    col()
        .key(format!("{}-list", group.key()))
        .w_full()
        .role("group")
        .label(said)
        .child(title(said, look))
        .children(lines)
}
