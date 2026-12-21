//! What is known about the thread under the pointer, beside its row.

use crucible_kit::Look;
use crucible_theme::{font, icons};
use rune::{El, col, icon, row, text};
use rune_kit::{HoverCard, Placement};

use super::row::anchor;
use crate::app::App;
use crate::emblem::{self, emblem};
use crate::others::Thing;
use crate::overview;
use crate::picker::effort_name;

pub fn card(app: &App, look: &Look, layer: &mut Vec<El>) {
    let (t, texts, list) = (&look.theme.t, look.texts, &app.list);
    // A menu, a drag or a name that is written have the place for themselves.
    let busy = list.menu.is_some() || list.dragged.is_some() || list.renaming.is_some();
    let Some(thread) = list.pointed.filter(|_| !busy).and_then(|it| app.state.threads.get(&it)) else {
        return;
    };
    let line = |key: &str, sign: El, said: String| {
        let said = text(said).font(font::SMALL).color(t.muted_foreground).truncate().shrink();
        row().key(key.to_owned()).w_full().h(20.0).gap(8.0).center_y().child(sign).child(said)
    };
    let sign = |glyph| icon(glyph, 14.0).color(t.muted_foreground).a11y_hidden();
    let title = if thread.title.is_empty() { texts.new_thread } else { &thread.title };
    let project = overview::project(app, thread);
    let shared = || app.repositories.get(&thread.project?)?.as_ref()?.branch.clone();
    let branch = thread.branch.clone().or_else(shared);
    let model = app.account_of(thread).map(|of| {
        let model = thread.model.as_ref().and_then(|id| of.models.iter().find(|it| it.id == *id));
        let model = model.or(of.models.first()).map_or(of.name.as_str(), |it| it.name.as_str());
        let effort = thread.effort.as_deref().map(|it| effort_name(Some(it), texts));
        let said = std::iter::once(model.to_owned()).chain(effort).collect::<Vec<_>>().join(" ");
        line("model", emblem::agent(&of.provider, look, 14.0), said)
    });
    let place = if thread.branch.is_some() { texts.own_worktree } else { texts.project_folder };
    let (machine, of) = match app.machine_of(Thing::Thread(thread.id)) {
        Some(other) => (&icons::SERVER, other),
        None => (&icons::MONITOR, app.here.as_str()),
    };
    let body = col()
        .w_full()
        .px(8.0)
        .py(6.0)
        .gap(3.0)
        .child(text(title.to_owned()).key("title").font(font::UI_MEDIUM).color(t.foreground).wrap())
        .children(project.map(|it| line("project", emblem(app, it, look, 14.0), it.name.clone())))
        .child(line("machine", sign(machine), of.to_owned()))
        .children(branch.map(|it| line("branch", sign(&icons::GIT_BRANCH), it)))
        .child(line("folder", sign(&icons::FOLDER), place.to_owned()))
        .children(model);
    HoverCard::new("thread-card")
        .anchor_key(anchor(thread.id))
        .placement(Placement::RightStart)
        .gutter(10.0)
        .width(280.0)
        .open(true)
        .child(body)
        .build_overlay(&look.theme.kit, layer);
}
