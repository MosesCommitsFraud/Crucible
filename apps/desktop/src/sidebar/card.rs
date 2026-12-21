//! What is known about the thread under the pointer, beside its row.

use crucible_kit::Look;
use crucible_theme::{font, icons};
use rune::{El, TextStyle, col, icon, row, text};
use rune_kit::{HoverCard, Placement};

use super::row::anchor;
use crate::app::App;
use crate::emblem::{self, emblem};
use crate::others::Thing;
use crate::overview;

/// The title is closer than elsewhere, as it may take several lines.
const TITLE: TextStyle = TextStyle { line_height: 15.0, ..font::SMALL_MEDIUM };

pub fn card(app: &App, look: &Look, layer: &mut Vec<El>) {
    let (t, texts, list) = (&look.theme.t, look.texts, &app.list);
    // A menu, a drag or a name that is written have the place for themselves.
    let busy = list.menu.is_some() || list.dragged.is_some() || list.renaming.is_some();
    let Some(thread) = list.pointed.filter(|_| !busy).and_then(|it| app.state.threads.get(&it)) else {
        return;
    };
    let line = |key: &str, sign: El, said: String, quiet: bool| {
        let ink = if quiet { t.muted_foreground } else { t.foreground.alpha(0.75) };
        let said = text(said).font(font::SMALL).color(ink).truncate_middle().shrink();
        let sign = row().size(16.0, 16.0).center().child(sign).a11y_hidden();
        row().key(key.to_owned()).w_full().h(16.0).gap(6.0).center_y().child(sign).child(said)
    };
    let sign = |glyph| icon(glyph, 12.0).color(t.muted_foreground);
    let title = if thread.title.is_empty() { texts.new_thread } else { &thread.title };
    let project = overview::project(app, thread);
    let shared = || app.repositories.get(&thread.project?)?.as_ref()?.branch.clone();
    let branch = thread.branch.clone().or_else(shared);
    let folder =
        thread.branch.is_some().then(|| thread.workdir.rsplit(['/', '\\']).find(|it| !it.is_empty()));
    let model = app.account_of(thread).map(|of| {
        let model = thread.model.as_ref().and_then(|id| of.models.iter().find(|it| it.id == *id));
        let model = model.or(of.models.first()).map_or(of.name.as_str(), |it| it.name.as_str());
        let sign = emblem::agent_in(&of.provider, t.muted_foreground, 12.0).opacity(0.6);
        line("model", sign, model.to_owned(), false)
    });
    let (machine, of) = match app.machine_of(Thing::Thread(thread.id)) {
        Some(other) => (&icons::SERVER, other),
        None => (&icons::MONITOR, app.here.as_str()),
    };
    let title = text(title.to_owned()).key("title").font(TITLE).color(t.foreground).wrap();
    let lines = col()
        .key("lines")
        .w_full()
        .gap(6.0)
        .children(project.map(|it| line("project", emblem(app, it, look, 12.0), it.name.clone(), false)))
        .child(line("machine", sign(machine), of.to_owned(), false))
        .children(branch.map(|it| line("branch", sign(&icons::GIT_BRANCH), it, true)))
        .children(folder.flatten().map(|it| line("folder", sign(&icons::FOLDER_GIT_2), it.to_owned(), true)))
        .children(model);
    HoverCard::new("thread-card")
        .anchor_key(anchor(thread.id))
        .placement(Placement::RightStart)
        .gutter(4.0)
        .min_width(0.0)
        .open(true)
        .child(col().px(8.0).py(8.0).gap(8.0).child(title).child(lines))
        .build_overlay(&look.theme.kit, layer);
}
