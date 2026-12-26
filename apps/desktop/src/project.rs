//! What a project has besides its threads: its actions, and what its repository and its forge know.

use crucible_kit::{Button, Kind, Look, button};
use crucible_proto::{Project, ProjectId};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, ScrollSpec, Tx, col, icon, row, spacer, text};

use crate::actions::{said_keys, view::glyph};
use crate::app::App;
use crate::emblem::emblem;

/// What the page of a project lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Listed {
    Actions,
    History,
    Names,
    Releases,
    /// The runs of the workflows of GitHub Actions.
    Runs,
}

/// The page with one of the lists, if one is open.
pub fn page(app: &App, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    let listed = app.listed?;
    let project = app.project().and_then(|it| app.state.projects.get(&it))?;
    let list = match listed {
        Listed::Actions => actions(app, project, look),
        Listed::History => crate::history::list(app, look, layer),
        Listed::Names => crate::stand::list(app, look),
        Listed::Releases => crate::releases::list(app, look),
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
    let waiting = app.pull_list.waiting(id).map(<[_]>::len);
    // A number behind a tab, grey, where one says something. Some lead to a page for all projects.
    let tab = |name: &str, key: &str, count: Option<usize>, it: Result<Listed, fn(&mut App, ProjectId)>| {
        let count = count.filter(|it| *it > 0);
        let shown = it.ok() == Some(listed);
        let color = if shown { look.theme.text } else { look.theme.muted };
        let face = row().key(key.to_owned()).h(size::ROW).px(10.0).center_y().radius(size::CONTROL_RADIUS);
        // The chosen one stands out like a button.
        let calm = &look.theme.calm;
        let face = if shown { face.fill(calm.held) } else { face.hover_fill(calm.rest) };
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
            .on_press(move |app: &mut App| match it {
                Ok(it) => app.list_on_page(it),
                Err(go) => go(app, id),
            })
    };
    row()
        .key("lists")
        .w_full()
        // Without room for all of them in one line, they take two.
        .flex_wrap()
        .role("tablist")
        .child(tab(texts.issues, "issues-tab", None, Err(App::show_issues_of)))
        .child(tab(texts.pull_requests, "pulls-tab", waiting, Err(App::show_pulls_of)))
        .child(tab(texts.history, "history-tab", None, Ok(Listed::History)))
        .child(tab(texts.names, "names-tab", None, Ok(Listed::Names)))
        .child(tab(texts.releases, "releases-tab", None, Ok(Listed::Releases)))
        .child(tab(texts.runs, "runs-tab", None, Ok(Listed::Runs)))
        .child(tab(texts.actions, "actions-tab", Some(app.actions_of(project).len()), Ok(Listed::Actions)))
}

fn actions(app: &App, project: &Project, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let id = project.id;
    let add = button(look, texts.add_action, false, true, move |app: &mut App, tx: &mut Tx| {
        app.edit_action(Some(id), None, tx);
    });
    let rows = app.actions_of(project).iter().enumerate().map(|(index, it)| {
        let label = texts.edit_named.replacen("{}", &it.name, 1);
        let edit = Button::sign(&icons::SETTINGS, &label)
            .kind(Kind::GhostMuted)
            .sign_size(14.0)
            .build(look, move |app: &mut App, tx: &mut Tx| app.edit_action(Some(id), Some(index), tx));
        line(format!("action-{index}"), look)
            .child(icon(glyph(it.sign), size::ICON).color(theme.muted).a11y_hidden())
            .child(text(it.name.clone()).font(font::UI).color(theme.text).truncate().max_w(200.0))
            .child(text(it.command.clone()).font(font::CODE).color(theme.muted).truncate().grow(1.0).shrink())
            .children(said_keys(index, it, texts).map(|it| text(it).font(font::SMALL).color(theme.muted)))
            .child(edit.key("edit"))
    });
    col()
        .key("actions-list")
        .w_full()
        .gap(1.0)
        .child(hint(texts.actions_detail, look))
        .children(rows)
        .child(row().w_full().pt(8.0).child(spacer()).child(add.key("add-action")))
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
        .hover(look.theme.calm.rest)
}

pub fn hint(said: &str, look: &Look) -> El {
    text(said.to_owned()).key("hint").font(font::UI).color(look.theme.muted).wrap().px(10.0).py(6.0)
}
