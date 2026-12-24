//! What the model for new threads is told, as a small button beside it that opens all of its choices.

use crucible_kit::{Look, well};
use crucible_proto::{Chosen, Extra};
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, FocusGroupAxis, Tx, col, icon, row, text};
use rune_kit::{Placement, Popover};

use super::options::{Group, groups};
use super::{Wish, picked, title};
use crate::app::{App, Setup};

const WIDTH: f32 = 160.0;

impl App {
    /// The model is set with it. One that was only there because nothing was set is the user's from then on.
    fn tell_default(&mut self, wish: Wish, extra: Option<Extra>, id: Option<String>) {
        self.popped = None;
        let Some((account, model)) = picked(self, wish) else { return };
        let (account, model) = (account.id.clone(), model.id.clone());
        let before = self.default_model(wish).cloned();
        let mut chosen = before.filter(|it| it.account == account && it.model == model).unwrap_or(Chosen {
            account,
            model,
            effort: None,
            extras: Default::default(),
        });
        match (extra, id) {
            (None, id) => chosen.effort = id,
            (Some(extra), Some(id)) => _ = chosen.extras.insert(extra, id),
            (Some(extra), None) => _ = chosen.extras.remove(&extra),
        }
        self.choose_default(wish, Some(chosen));
    }
}

/// `None` where the model cannot be told anything.
pub fn traits(
    app: &App,
    wish: Wish,
    (key, label): (&'static str, &str),
    look: &Look,
    layer: &mut Vec<El>,
) -> Option<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let (account, model) = picked(app, wish)?;
    let mut groups = groups(account, model);
    // Nothing else is passed on for a short text.
    groups.retain(|it| it.extra.is_none() || !wish.writes());
    let first = groups.first()?;
    // For a short text, the daemon says what it takes by itself.
    let set = app
        .default_model(wish)
        .or_else(|| app.writer(wish))
        .filter(|it| it.account == account.id && it.model == model.id);
    let setup = set.map_or_else(Setup::default, |it| Setup {
        effort: it.effort.clone(),
        extras: it.extras.clone(),
        ..Setup::default()
    });
    let changed = groups.iter().filter(|it| it.chosen(&setup) > 0);
    let said: Vec<_> =
        changed.map(|it| it.name(Some(model), it.choices[it.chosen(&setup)].as_deref(), texts)).collect();
    let said = if said.is_empty() { texts.effort_default.to_owned() } else { said.join(" · ") };
    let open = app.popped == Some(key);
    let focused = first.line_key(first.choices[first.chosen(&setup)].as_ref());
    let face = well(look)
        .key(key)
        .h(28.0)
        .px(9.0)
        .gap(6.0)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{label}, {}: {said}", first.title(texts)))
        .expanded(open)
        .focusable(true)
        .focus_ring(1.0, -1.0, look.theme.calm.ring)
        .child(icon(&icons::GAUGE, size::ICON).color(t.muted_foreground).a11y_hidden())
        .child(text(said).key("said").font(font::UI).color(t.foreground).truncate().shrink())
        .on_press(move |app: &mut App, tx: &mut Tx| app.pop(key, focused.clone(), tx));
    let face = if open { face } else { face.hover_fill(look.theme.calm.held) };
    let mut popover = Popover::new(format!("{key}-choices"))
        .trigger(face)
        .label(label)
        .open(open)
        .placement(Placement::BottomStart)
        .padding(5.0)
        .width(WIDTH)
        .on_close(|app: &mut App| app.popped = None);
    if open {
        let parts = groups.iter().map(|it| {
            let lines = it.choices.iter().cloned().enumerate().map(|(at, id)| {
                let name = it.name(Some(model), id.as_deref(), texts);
                line(it, id, name, at == it.chosen(&setup), wish, look)
            });
            col()
                .key(format!("{}-list", it.key()))
                .w_full()
                .role("group")
                .label(it.title(texts))
                .child(title(it.title(texts), look))
                .children(lines)
        });
        let all = col().key("choices").w_full().focus_group().focus_group_axis(FocusGroupAxis::Vertical);
        popover = popover.child(all.no_focus_follows().children(parts));
    }
    Some(popover.build(&look.theme.kit, layer))
}

fn line(group: &Group, id: Option<String>, name: String, on: bool, wish: Wish, look: &Look) -> El {
    let t = &look.theme.t;
    let calm = &look.theme.calm;
    let near = if on { calm.held } else { calm.rest };
    let extra = group.extra;
    row()
        .key(group.line_key(id.as_ref()))
        .w_full()
        .h(28.0)
        .px(8.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .fill(if on { calm.rest } else { Color::TRANSPARENT })
        .hover_fill(near)
        .cursor(Cursor::Pointer)
        .role("menuitemradio")
        .label(name.clone())
        .checked(on)
        .focusable(true)
        .no_focus_ring()
        .focus_highlight(near)
        .child(text(name).font(font::UI).color(t.foreground).truncate())
        .on_press(move |app: &mut App| app.tell_default(wish, extra, id.clone()))
}
