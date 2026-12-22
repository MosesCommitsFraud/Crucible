//! What a project has besides its threads: its actions, and what its repository and its forge know.

use crucible_kit::{Look, button};
use crucible_proto::Project;
use crucible_theme::{font, size};
use rune::{Cursor, El, ScrollSpec, Tx, col, row, spacer, text};

use crate::app::App;
use crate::emblem::emblem;

/// Below this height the window has less room above what a page is about.
pub const LOW: f32 = 640.0;

/// What the page of a project lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Listed {
    Actions,
    History,
    Names,
    Releases,
    Issues,
    /// The runs of the workflows of GitHub Actions.
    Runs,
}

/// The page with one of the lists, if one is open.
pub fn page(app: &App, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    let listed = app.listed?;
    let project = app.project().and_then(|it| app.state.projects.get(&it))?;
    let list = match listed {
        Listed::Actions => actions(project, look),
        Listed::History => crate::history::list(app, look, layer),
        Listed::Names => crate::stand::list(app, look),
        Listed::Releases => crate::releases::list(app, look),
        Listed::Issues => crate::issues::list(app, look, layer),
        Listed::Runs => crate::runs::list(app, look),
    };
    let head = row()
        .key("head")
        .w_full()
        .gap(8.0)
        .pb(12.0)
        .center_y()
        .child(emblem(app, project, look, 20.0))
        .child(
            text(project.name.clone())
                .key("name")
                .font(font::TITLE)
                .color(look.theme.t.foreground)
                .truncate()
                .shrink(),
        );
    let body = col()
        .key("project")
        .w_full()
        .max_w(look.chat)
        .shrink()
        .gap(4.0)
        .child(head)
        .child(tabs(app, project, listed, look))
        .child(list);
    let place = row().w_full().px(size::PAGE_SIDE).pt(16.0).pb(24.0).justify_center().child(body);
    let main = col().key("main").w_full().grow(1.0).min_h(0.0);
    Some(main.scroll(ScrollSpec::default()).child(place))
}

fn tabs(app: &App, project: &Project, listed: Listed, look: &Look) -> El {
    let (texts, id) = (look.texts, project.id);
    // A number behind a tab, grey, where one says something.
    let tab = |name: &str, key: &str, it: Option<Listed>, count: Option<usize>| {
        let count = count.filter(|it| *it > 0);
        let shown = Some(listed) == it;
        let color = if shown { look.theme.text } else { look.theme.muted };
        let face = row().key(key.to_owned()).h(size::ROW).px(10.0).center_y().radius(size::CONTROL_RADIUS);
        // The chosen one stands out like a button.
        let face = if shown { crucible_kit::raised(look, face) } else { face.hover_fill(look.theme.raised) };
        face.cursor(Cursor::Pointer)
            .role("tab")
            .label(count.map_or_else(|| name.to_owned(), |it| format!("{name}, {it}")))
            .a11y_selected(shown)
            .focusable(true)
            .gap(6.0)
            .child(text(name.to_owned()).font(font::UI_MEDIUM).color(color))
            .children(
                count.map(|it| text(it.to_string()).key("count").font(font::SMALL).color(look.theme.muted)),
            )
            // The pull requests have a page for all projects.
            .on_press(move |app: &mut App| match it {
                Some(it) => app.list_on_page(it),
                None => app.show_pulls_of(id),
            })
    };
    row()
        .key("lists")
        .w_full()
        // Without room for all of them in one line, they take two.
        .flex_wrap()
        .role("tablist")
        .child(tab(texts.issues, "issues-tab", Some(Listed::Issues), None))
        .child(tab(texts.pull_requests, "pulls-tab", None, app.pull_list.waiting(id).map(<[_]>::len)))
        .child(tab(texts.history, "history-tab", Some(Listed::History), None))
        .child(tab(texts.names, "names-tab", Some(Listed::Names), None))
        .child(tab(texts.releases, "releases-tab", Some(Listed::Releases), None))
        .child(tab(texts.runs, "runs-tab", Some(Listed::Runs), None))
        .child(tab(texts.actions, "actions-tab", Some(Listed::Actions), Some(project.actions.len())))
}

fn actions(project: &Project, look: &Look) -> El {
    let theme = &look.theme;
    let id = project.id;
    let edit = button(look, look.texts.edit_actions, false, true, move |app: &mut App, tx: &mut Tx| {
        app.edit_actions(id, tx);
    });
    let rows = project.actions.iter().enumerate().map(|(index, it)| {
        let held = if cfg!(target_os = "macos") { "⌃" } else { "Alt+" };
        let keys = (index < 9).then(|| format!("{held}{}", index + 1));
        line(format!("action-{index}"), look)
            .child(text(it.name.clone()).font(font::UI).color(theme.text).truncate().max_w(200.0))
            .child(text(it.command.clone()).font(font::CODE).color(theme.muted).truncate().grow(1.0).shrink())
            .children(keys.map(|it| text(it).font(font::SMALL).color(theme.muted)))
    });
    col()
        .key("actions-list")
        .w_full()
        .gap(1.0)
        .child(hint(look.texts.actions_detail, look))
        .children(rows)
        .child(row().w_full().pt(8.0).child(spacer()).child(edit.key("edit-actions")))
}

fn line(key: String, look: &Look) -> El {
    row()
        .key(key)
        .w_full()
        .h(size::ROW + 4.0)
        .px(10.0)
        .gap(10.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover(look.theme.raised)
}

pub fn hint(said: &str, look: &Look) -> El {
    text(said.to_owned()).key("hint").font(font::UI).color(look.theme.muted).wrap().px(10.0).py(6.0)
}
