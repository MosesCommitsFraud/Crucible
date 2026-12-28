//! The page of the pull requests as a graph: what goes on in one project, instead of the list.

use crucible_kit::{Button, Kind, Look, Segments, Size, spinner};
use crucible_proto::ProjectId;
use crucible_theme::{font, icons, size};
use rune::{El, Tx, col, icon, row, spacer, text};

use super::filters;
use crate::app::App;
use crate::emblem::emblem;
use crate::graph::live;
use crate::history::History;
use crate::way::Board;

impl App {
    /// Whether the page shows the graph right now.
    pub fn sees_pull_graph(&self) -> bool {
        self.board == Some(Board::Pulls) && self.pulls.viewing.is_none() && self.pull_list.wanted.graph
    }

    /// The project of the graph: the chosen one, or the one the user was at last.
    pub fn pull_graph_project(&self) -> Option<ProjectId> {
        let all: Vec<ProjectId> = self.pull_places().collect();
        let last = [self.pull_list.wanted.project, self.project(), self.history_project()];
        last.into_iter().flatten().find(|it| all.contains(it)).or(all.first().copied())
    }

    pub fn show_pull_graph(&mut self, on: bool) {
        self.want_pulls(|page| page.graph = on);
    }

    /// Asks for the graph if it is in sight. What is known of another project is gone then.
    pub fn look_at_pull_graph(&mut self) {
        if !self.sees_pull_graph() {
            return;
        }
        let project = self.pull_graph_project();
        if self.history_project() != project || self.history.file.is_some() {
            self.history = History::of(project, self.history.graph.shown);
        }
        self.look_at_graph();
    }

    fn refresh_pull_graph(&mut self) {
        self.history.graph.asking = false;
        self.look_at_pull_graph();
    }
}

/// Chooses between the list and the graph.
pub fn switch(app: &App, look: &Look) -> El {
    let texts = look.texts;
    let names = [texts.as_list, texts.as_graph];
    let at = usize::from(app.pull_list.wanted.graph);
    Segments::new("pulls-as", texts.pulls_as, &names, Some(at))
        .build(look, |app: &mut App, at, _: &mut Tx| app.show_pull_graph(at == 1))
}

/// The row above the graph.
pub fn tools(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let project = app.pull_graph_project().and_then(|it| app.state.projects.get(&it));
    let project = project.map(|it| {
        let muted = look.theme.t.muted_foreground;
        let arrow = icon(&icons::CHEVRON_DOWN, 12.0).color(muted.alpha(muted.a * 0.7)).a11y_hidden();
        let name = text(it.name.clone()).font(font::SMALL_MEDIUM).color(look.theme.t.foreground).truncate();
        let face = row()
            .key("project")
            .h(28.0)
            .px(8.0)
            .gap(6.0)
            .center_y()
            .max_w(280.0)
            .radius(size::CONTROL_RADIUS)
            .hover_fill(look.theme.calm.rest)
            .child(emblem(app, it, look, 16.0))
            .child(name)
            .child(arrow);
        filters::graph_project(app, it.id, face, look, layer)
    });
    let graph = &app.history.graph;
    // What is live is asked for again and again, and says so by itself.
    let asking = graph.known.is_none() && graph.asking;
    let again = Button::sign(&icons::REFRESH, look.texts.refresh_pulls).kind(Kind::GhostMuted).size(Size::Sm);
    row()
        .key("tools")
        .w_full()
        .center_y()
        .flex_wrap()
        .gap(8.0)
        .child(switch(app, look))
        .children(project)
        .child(spacer())
        .children(asking.then(|| spinner(look, size::ICON, look.theme.t.muted_foreground)))
        .child(again.build(look, App::refresh_pull_graph).key("again"))
}

pub fn body(app: &App, look: &Look) -> El {
    col().key("graph").w_full().children(live::list(app, look))
}
