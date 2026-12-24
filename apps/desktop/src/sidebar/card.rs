//! What is known about the thread under the pointer, beside its row.

use crucible_kit::Look;
use crucible_theme::{font, icons};
use rune::{Color, El, TextStyle, col, icon, row, text};
use rune_kit::{HoverCard, Placement};

use super::facts::{Facts, of_thread};
use super::row::anchor;
use crate::app::App;
use crate::emblem::{self, emblem};
use crate::others::Thing;
use crate::overview::{self, Status};

/// So many pull requests are named.
const MOST: usize = 4;
/// The title is closer than elsewhere, as it may take several lines.
const TITLE: TextStyle = TextStyle { line_height: 15.0, ..font::SMALL_MEDIUM };
/// A sentence that may take two lines.
const CLOSE: TextStyle = TextStyle { line_height: 16.0, ..font::SMALL };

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
    let drifted = app.has_drifted(thread);
    let facts = Facts::of(app, thread);
    let branch = facts.branch.map(str::to_owned);
    let pulls = facts.pulls.iter().take(MOST).map(|it| {
        let (glyph, ink, ..) = crate::pull::signs_of(it.number, it.state, it.checks, look);
        let said = format!("#{} {}", it.number, it.title);
        line(&format!("pull-{}", it.number), icon(glyph, 12.0).color(ink), said.trim_end().to_owned(), false)
    });
    let more = (facts.pulls.len().saturating_sub(MOST)) + facts.ended;
    let more = (more > 0).then(|| {
        let said = format!("{}: +{more}", texts.linked_pulls);
        line("pulls-more", sign(&icons::GIT_PULL_REQUEST_ARROW), said, true)
    });
    let folder =
        thread.branch.is_some().then(|| thread.workdir.rsplit(['/', '\\']).find(|it| !it.is_empty()));
    let model = app.account_of(thread).map(|of| {
        let model = thread.model.as_ref().and_then(|id| of.models.iter().find(|it| it.id == *id));
        let model = model.or(of.models.first()).map_or(of.name.as_str(), |it| it.name.as_str());
        let sign = emblem::dotted_sign(app, of, t.muted_foreground, 12.0);
        let said = match emblem::told_apart(app, of) {
            true => format!("{model} · {}", of.name),
            false => model.to_owned(),
        };
        line("model", sign, said, false)
    });
    let warns = |key: &str, said: &str, ink: Color| {
        let sign = row().size(16.0, 16.0).center().child(icon(&icons::ALERT_CIRCLE, 12.0).color(ink));
        let said = text(said.to_owned()).font(CLOSE).color(ink).wrap().min_w(0.0).shrink();
        row().key(key.to_owned()).w_full().gap(6.0).items_start().child(sign.a11y_hidden()).child(said)
    };
    let drifted = drifted.then(|| warns("drifted", texts.on_other_branch, t.warning));
    let run = app.terminals.iter().filter(|it| of_thread(it, thread.id)).count();
    let run = (run > 0).then(|| {
        let sign = icon(&icons::SQUARE_TERMINAL, 12.0).color(t.success_foreground);
        line("terminals", sign, (texts.terminals_run)(run), false)
    });
    let failed = match overview::status(app, thread) {
        Status::Failed => Some(warns("failed", texts.error_occurred, look.theme.error)),
        Status::Limited => Some(warns("failed", texts.limit_stopped, t.warning)),
        _ => None,
    };
    let home = app.home_of(Thing::Thread(thread.id));
    let (machine, of) = (app.picture_of(&home), app.name_of(&home));
    let title = text(title.to_owned()).key("title").font(TITLE).color(t.foreground).wrap();
    let lines = col()
        .key("lines")
        .w_full()
        .gap(6.0)
        .children(project.map(|it| line("project", emblem(app, it, look, 12.0), app.title_of(it), false)))
        .child(line("machine", sign(machine), of, false))
        .children(branch.map(|it| line("branch", sign(&icons::GIT_BRANCH), it, true)))
        .children(folder.flatten().map(|it| line("folder", sign(&icons::FOLDER_GIT_2), it.to_owned(), true)))
        .children(drifted)
        .children(pulls)
        .children(more)
        .children(model)
        .children(run)
        .children(failed);
    HoverCard::new("thread-card")
        .anchor_key(anchor(thread.id))
        .placement(Placement::RightStart)
        .gutter(4.0)
        .min_width(0.0)
        .open(true)
        .child(col().px(8.0).py(8.0).gap(8.0).child(title).child(lines))
        .build_overlay(&look.theme.kit, layer);
}
