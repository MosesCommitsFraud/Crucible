//! What a new user sees first: the agents and the projects these already know. All of it can be skipped.

use std::collections::BTreeSet;
use std::path::Path;

use crucible_kit::{Look, button, working};
use crucible_proto::KnownProject;
use crucible_theme::font;
use rune::{El, ScrollSpec, col, row, spacer, text};
use rune_kit::Checkbox;

use crate::agents;
use crate::app::{App, Connection};

#[derive(Default)]
pub struct Start {
    /// Until the user has skipped it or added a project.
    pub wanted: bool,
    /// `None` until the daemon has looked.
    pub known: Option<Vec<KnownProject>>,
    /// Their folders.
    pub chosen: BTreeSet<String>,
}

pub fn shown(app: &App) -> bool {
    app.start.wanted
        && app.connection == Connection::Connected
        && app.open.is_none()
        && app.state.projects.is_empty()
}

impl App {
    pub fn look_at_start(&self) {
        if let Some(link) = self.link.as_ref().filter(|_| shown(self)) {
            link.known_projects();
        }
    }

    fn skip_start(&mut self) {
        self.start = Start::default();
    }

    fn choose_known(&mut self, root: &str) {
        let chosen = &mut self.start.chosen;
        if !chosen.remove(root) {
            chosen.insert(root.to_owned());
        }
    }

    fn choose_all_known(&mut self) {
        let start = &mut self.start;
        let known = start.known.iter().flatten().map(|it| it.root.clone());
        start.chosen = if all(start) { BTreeSet::new() } else { known.collect() };
    }

    /// The first one is open afterwards.
    fn add_known(&mut self) {
        let mut start = std::mem::take(&mut self.start);
        let mut known = start.known.take().unwrap_or_default();
        known.retain(|it| start.chosen.contains(&it.root));
        let mut first = None;
        for project in &known {
            self.add_project(Path::new(&project.root));
            first = first.or(self.project);
        }
        self.project = first;
    }
}

fn all(start: &Start) -> bool {
    start.known.as_ref().is_some_and(|it| it.len() == start.chosen.len())
}

pub fn page(app: &App, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let said = |key: &str, it: &str| text(it.to_owned()).key(key).font(font::UI).color(theme.muted).wrap();
    let check = row()
        .key("check-row")
        .w_full()
        .pt(12.0)
        .gap(8.0)
        .center_y()
        .child(spacer())
        .children(app.agents.checking.then(|| working(look, theme.muted)))
        .child(
            button(look, texts.check_again, false, !app.agents.checking, App::check_accounts).key("check"),
        );
    let agents = col()
        .key("agents")
        .w_full()
        .children(app.accounts.iter().map(|it| agents::agent(app, it, look)))
        .child(check);
    let body = col()
        .key("start")
        .w_full()
        .max_w(look.chat)
        .shrink()
        .child(text(texts.set_up).key("title").font(font::TITLE).color(theme.text).pb(4.0))
        .child(said("detail", texts.set_up_detail).pb(12.0))
        .child(agents)
        .children(projects(app, look));
    let count = app.start.chosen.len();
    let add = match count {
        0 => texts.add_chosen.to_owned(),
        count => format!("{} ({count})", texts.add_chosen),
    };
    let buttons = row()
        .key("buttons")
        .w_full()
        .max_w(look.chat)
        .shrink()
        .gap(8.0)
        .child(spacer())
        .child(button(look, texts.skip, false, true, App::skip_start).key("skip"))
        .child(button(look, &add, true, count > 0, App::add_known).key("add"));
    col()
        .key("main")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(
            col()
                .key("page")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .child(row().w_full().px(24.0).py(24.0).justify_center().child(body)),
        )
        .child(
            row()
                .key("buttons-place")
                .w_full()
                .px(24.0)
                .py(12.0)
                .justify_center()
                .border_sides([1.0, 0.0, 0.0, 0.0], theme.line)
                .child(buttons),
        )
}

fn projects(app: &App, look: &Look) -> Vec<El> {
    let (theme, texts, start) = (&look.theme, look.texts, &app.start);
    let head = row()
        .key("known-head")
        .w_full()
        .pt(28.0)
        .pb(4.0)
        .gap(8.0)
        .center_y()
        .child(text(texts.known_projects).font(font::UI_MEDIUM).color(theme.text))
        .children(start.known.is_none().then(|| working(look, theme.muted)));
    let said =
        |it: &str| text(it.to_owned()).key("known-detail").font(font::UI).color(theme.muted).wrap().pb(8.0);
    let Some(known) = &start.known else { return vec![head] };
    if known.is_empty() {
        return vec![head, said(texts.no_known)];
    }
    let every = Checkbox::new(all(start))
        .indeterminate(!start.chosen.is_empty() && !all(start))
        .label(texts.choose_all)
        .on_toggle(App::choose_all_known)
        .build(&theme.kit);
    let every = row().key("every").w_full().h(40.0).center_y().child(every.key("check"));
    let home = std::env::home_dir();
    let rows = known.iter().map(|it| project(it, start.chosen.contains(&it.root), home.as_deref(), look));
    [head, said(texts.known_detail), every].into_iter().chain(rows).collect()
}

fn project(project: &KnownProject, chosen: bool, home: Option<&Path>, look: &Look) -> El {
    let theme = &look.theme;
    let root = project.root.clone();
    let path = Path::new(&root);
    let name = path.file_name().map_or(root.clone().into(), |it| it.to_string_lossy());
    let place = match home.and_then(|it| path.strip_prefix(it).ok()) {
        Some(inside) => Path::new("~").join(inside).to_string_lossy().into_owned(),
        None => root.clone(),
    };
    let said = col()
        .gap(2.0)
        .child(text(name.to_string()).key("name").font(font::UI).color(theme.text).wrap_anywhere())
        .child(text(place.clone()).key("place").font(font::SMALL).color(theme.muted).wrap_anywhere());
    let check = Checkbox::new(chosen).label(name).description(place).content(said).wrap_anywhere();
    let check = check.on_toggle({
        let root = root.clone();
        move |app: &mut App| app.choose_known(&root)
    });
    row()
        .key(root)
        .w_full()
        .min_h(52.0)
        .py(10.0)
        .gap(16.0)
        .center_y()
        .border_sides([1.0, 0.0, 0.0, 0.0], theme.line)
        .child(row().key("choose").grow(1.0).w(0.0).child(check.build(&theme.kit).key("check")))
        .child(text(project.agents.join(", ")).key("agents").font(font::SMALL).color(theme.muted))
}
