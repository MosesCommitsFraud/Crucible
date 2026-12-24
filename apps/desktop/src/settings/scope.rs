//! For which projects the settings on a page are: for all of them, or for one that does something differently.

use crucible_kit::{Button, Kind, Look, Size, Sunk, well};
use crucible_proto::{ProjectId, Start};
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, FocusGroupAxis, ScrollSpec, TextEdit, Tx, col, el, icon, row, text};
use rune_kit::{Placement, Popover, TextInput};

use super::lines::put_back;
use crate::app::App;
use crate::emblem::emblem;
use crate::writing::Say;

const PROJECTS: &str = "scope-projects";
const SEARCH: &str = "scope-search";
/// From so many projects on, one can search them.
const MANY: usize = 7;

impl App {
    /// The project whose settings are shown. One that is gone meanwhile is none.
    pub fn scope(&self) -> Option<ProjectId> {
        self.scope.filter(|it| self.state.projects.contains_key(it))
    }

    pub fn show_scope(&mut self, project: Option<ProjectId>) {
        // What was typed is for the one that was shown until now.
        for say in Say::ALL {
            if self.said.get(say).focused {
                self.keep_said(say);
                self.said.edit(say).focused = false;
            }
        }
        self.scope = project;
        self.popped = None;
        self.close_picker();
        self.picks.clear();
        self.project_name.focused = false;
        self.name_known();
        self.read_said();
        if let (Some(project), Some(link)) = (self.scope(), &self.link) {
            link.setup(project);
            link.declared(project);
        }
        if let Some(project) = self.scope() {
            self.look_at_tracked(project);
        }
    }

    /// What the project shown says itself.
    pub fn own_start(&self) -> Option<Start> {
        self.scope().map(|it| self.state.defaults.projects.get(&it).cloned().unwrap_or_default())
    }

    /// Changes how new threads start, of the project shown or of all.
    pub fn change_start(&mut self, change: impl FnOnce(&mut Start)) {
        let scope = self.scope();
        self.set_defaults(|it| {
            let Some(project) = scope else { return change(&mut it.start) };
            let own = it.projects.entry(project).or_default();
            change(own);
            if *own == Start::default() {
                it.projects.remove(&project);
            }
        });
    }
}

/// Where a value comes from, and the way back to the one that would be there without it.
pub fn signs(
    app: &App,
    look: &Look,
    layer: &mut Vec<El>,
    origin: Origin,
    back: Option<fn(&mut App, &mut Tx)>,
) -> El {
    let reset = back.map(|it| put_back(look, it));
    row().key("signs").gap(6.0).center_y().child(origin.sign(app, look, layer)).children(reset)
}

/// The button that says what was chosen in the sentence.
pub fn face(name: &str, label: &str, picture: Option<El>, open: bool, look: &Look) -> El {
    let t = &look.theme.t;
    let arrow = icon(&icons::CHEVRON_DOWN, 14.0).color(t.muted_foreground.alpha(t.muted_foreground.a * 0.7));
    let face = well(look)
        .h(28.0)
        .max_w(288.0)
        .pl(10.0)
        .pr(8.0)
        .gap(4.0)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{label}: {name}"))
        .expanded(open)
        .focusable(true)
        .focus_ring(1.0, -1.0, look.theme.calm.ring)
        .children(picture.map(|it| it.mr(2.0)))
        .child(
            text(name.to_owned()).key("name").font(font::LINE_MEDIUM).color(t.foreground).truncate().shrink(),
        )
        .child(arrow.a11y_hidden());
    let held = look.theme.calm.held;
    if open { face.fill(held) } else { face.hover_fill(held) }
}

/// A line of the list that such a button opens.
pub fn choice(name: &str, picture: Option<El>, on: bool, look: &Look) -> El {
    let (t, calm) = (&look.theme.t, &look.theme.calm);
    let near = if on { calm.held } else { calm.rest };
    let check = on.then(|| icon(&icons::CHECK, 14.0).color(t.foreground).a11y_hidden());
    let said = text(name.to_owned()).font(font::LINE).color(t.foreground).truncate();
    row()
        .w_full()
        .h(28.0)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .fill(if on { calm.rest } else { Color::TRANSPARENT })
        .hover_fill(near)
        .cursor(Cursor::Pointer)
        .role("menuitemradio")
        .label(name.to_owned())
        .checked(on)
        .focusable(true)
        .no_focus_ring()
        .focus_highlight(near)
        .children(picture)
        .child(row().grow(1.0).min_w(0.0).child(said))
        .children(check)
}

/// The line for all of them, apart from the others.
pub fn all_first(line: El, look: &Look) -> [El; 2] {
    let rule = el().w_full().h(1.0).fill(look.theme.t.border).a11y_hidden();
    [line, row().key("rule").w_full().px(8.0).py(4.0).child(rule)]
}

/// The sentence above a page whose settings can differ from project to project.
pub fn sentence(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let here = super::across::here(app, look, layer);
    whole(app, look, here, layer)
}

/// The same with `on`, which says for which computers.
pub fn whole(app: &App, look: &Look, on: El, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let project = app.scope().and_then(|it| app.state.projects.get(&it));
    let name = project.map_or_else(|| texts.all_projects.to_owned(), |it| app.told_apart(it));
    let open = app.popped == Some(PROJECTS);
    let key_of = |it: Option<ProjectId>| it.map_or("scope-all".to_owned(), |it| format!("scope-{it}"));
    let projects = crate::overview::projects(app);
    let many = projects.len() >= MANY;
    let first = if many { SEARCH.to_owned() } else { key_of(app.scope()) };
    let face = face(&name, texts.scope, project.map(|it| emblem(app, it, look, 14.0)), open, look)
        .key(PROJECTS)
        .on_press(move |app: &mut App, tx: &mut Tx| {
            app.scope_search = TextEdit::new("");
            app.pop(PROJECTS, first.clone(), tx);
        });
    let mut popover = Popover::new("scope-choices")
        .trigger(face)
        .label(texts.scope)
        .open(open)
        .placement(Placement::BottomStart)
        .padding(5.0)
        .width(298.0)
        .on_close(|app: &mut App| app.popped = None);
    if open {
        let sought = app.scope_search.text.trim().to_lowercase();
        let has = |it: &str| sought.is_empty() || it.to_lowercase().contains(&sought);
        let line = |it: Option<ProjectId>, picture: Option<El>, name: &str| {
            choice(name, picture, it == app.scope(), look)
                .key(key_of(it))
                .on_press(move |app: &mut App| app.show_scope(it))
        };
        let all = has(texts.all_projects).then(|| all_first(line(None, None, texts.all_projects), look));
        let shown: Vec<_> = projects
            .iter()
            .filter(|it| has(&it.name) || has(&it.root))
            .map(|it| line(Some(it.id), Some(emblem(app, it, look, 14.0)), &app.told_apart(it)))
            .collect();
        let nothing = (all.is_none() && shown.is_empty()).then(|| {
            text(texts.no_matches).key("nothing").font(font::SMALL).color(t.muted_foreground).px(8.0).py(8.0)
        });
        let search = many.then(|| {
            TextInput::new(&app.scope_search)
                .label(texts.search_projects)
                .placeholder(texts.search_projects)
                .width(None)
                .on_edit(|app: &mut App| &mut app.scope_search)
                .build(&look.theme.kit)
                .sunk_line(look)
                .key(SEARCH)
        });
        let list = col()
            .key("projects")
            .w_full()
            .min_h(0.0)
            .shrink()
            .max_h(320.0)
            .scroll(ScrollSpec::default())
            .focus_group()
            .focus_group_axis(FocusGroupAxis::Vertical)
            .no_focus_follows()
            .children(all.into_iter().flatten())
            .children(shown)
            .children(nothing);
        let body = col().w_full().min_h(0.0).shrink().gap(4.0).children(search).child(list);
        popover = popover.child(body);
    }
    let field = popover.build(&look.theme.kit, layer);
    let words = text(texts.applies_for).key("words").font(font::UI).color(t.muted_foreground);
    row()
        .key("scope")
        .w_full()
        .px(16.0)
        .pb(32.0)
        .gap(6.0)
        .center_y()
        .flex_wrap()
        .child(words)
        .child(field)
        .child(on)
}

/// Where the value of a setting comes from.
pub struct Origin {
    pub key: &'static str,
    /// What the project shown says, if one is shown, then what is set for all, each if it says anything.
    pub own: Option<String>,
    pub all: Option<String>,
    pub usual: String,
    /// The projects that say something else, while all are shown.
    pub others: Vec<(ProjectId, String)>,
    /// Makes them all say nothing.
    pub clear: fn(&mut App),
}

impl App {
    /// What [`Origin`] shows of other projects, from what each of them says.
    pub fn others_say<'a, T: 'a>(
        &self,
        all: impl IntoIterator<Item = (&'a ProjectId, &'a T)>,
        said: impl Fn(&T) -> Option<String>,
    ) -> Vec<(ProjectId, String)> {
        let shown =
            all.into_iter().filter(|(id, _)| self.scope().is_none() && self.state.projects.contains_key(id));
        shown.filter_map(|(id, it)| Some((*id, said(it)?))).collect()
    }
}

impl Origin {
    /// A small sign beside the name. Where nothing is to be said, it waits for the pointer.
    pub fn sign(self, app: &App, look: &Look, layer: &mut Vec<El>) -> El {
        let (t, texts) = (&look.theme.t, look.texts);
        let (key, clear, scoped) = (self.key, self.clear, app.scope().is_some());
        let named = |id: &ProjectId| app.state.projects.get(id).map(|it| it.name.clone()).unwrap_or_default();
        let others: Vec<_> = self.others.into_iter().map(|(id, said)| (id, named(&id), said)).collect();
        let summary = match (&self.own, &self.all) {
            (Some(_), _) => texts.origin_own,
            (None, _) if scoped => texts.origin_inherited,
            (None, Some(_)) => texts.origin_all,
            _ => texts.origin_usual,
        };
        let summary = match others.len() {
            0 => summary.to_owned(),
            count => format!("{summary} · {}", (texts.overrides)(count)),
        };
        let open = app.popped == Some(key);
        let quiet = !scoped && others.is_empty() && !open;
        let said = format!("{summary}. {}", texts.origin_shows);
        let ink = if self.own.is_some() { t.primary } else { t.muted_foreground };
        let button = Button::sign(&icons::LAYERS, &said).kind(Kind::GhostMuted).size(Size::Micro);
        let first = format!("{key}-list");
        let button = button.sign_size(12.0).help(&summary).ink(ink).build(look, {
            let first = first.clone();
            move |app: &mut App, tx: &mut Tx| app.pop(key, first.clone(), tx)
        });
        let mut popover = Popover::new(format!("{key}-popover"))
            .trigger(button.key(key))
            .label(&summary)
            .open(open)
            .placement(Placement::BottomStart)
            .padding(0.0)
            .width(320.0)
            .on_close(|app: &mut App| app.popped = None);
        if open {
            let own = scoped.then_some((texts.project, self.own.clone()));
            let usual = Some((texts.origin_built_in, Some(self.usual.clone())));
            let layers: Vec<_> = own.into_iter().chain([(texts.environment, self.all.clone())]).collect();
            let layers: Vec<_> = layers.into_iter().chain(usual).collect();
            let wins = layers.iter().position(|it| it.1.is_some());
            let lines = layers.iter().enumerate().map(|(at, (name, value))| {
                let on = wins == Some(at);
                let ink = if on { t.foreground } else { t.muted_foreground };
                let check = if on {
                    icon(&icons::CHECK, 14.0).color(t.primary).a11y_hidden()
                } else {
                    el().size(14.0, 14.0)
                };
                let value = value.clone().unwrap_or_else(|| texts.inherits.to_owned());
                let style = if on { font::UI_MEDIUM } else { font::UI };
                let ground = Color { a: 0.06, ..t.foreground };
                row()
                    .key(format!("layer-{at}"))
                    .w_full()
                    .h(28.0)
                    .px(8.0)
                    .gap(6.0)
                    .center_y()
                    .radius(6.0)
                    .fill(if on { ground } else { Color::TRANSPARENT })
                    .role("listitem")
                    .child(text(*name).font(style).color(ink).grow(1.0))
                    .child(text(value).font(font::UI).color(ink).truncate().max_w(128.0))
                    .child(check)
            });
            let mut body = col()
                .key(first)
                .w_full()
                .px(12.0)
                .py(10.0)
                .focusable(true)
                .no_focus_ring()
                .child(col().key("layers").w_full().role("list").children(lines));
            if !others.is_empty() {
                let reset = if others.len() == 1 { texts.reset_it } else { texts.reset_all };
                let all = Button::new(reset).kind(Kind::GhostMuted).size(Size::Micro);
                let all = all.build(look, move |app: &mut App| {
                    app.popped = None;
                    clear(app);
                });
                let head = text(texts.overridden_by).font(font::SMALL).color(t.muted_foreground).grow(1.0);
                let head = row().key("head").w_full().px(8.0).center_y().child(head).child(all.key("all"));
                let lines = others.into_iter().map(|(id, name, value)| {
                    let go = Button::new(&name).kind(Kind::Ghost).size(Size::Xs);
                    let go = go.build(look, move |app: &mut App| app.show_scope(Some(id))).key("open");
                    let value = text(value).font(font::UI).color(t.muted_foreground).truncate();
                    row()
                        .key(format!("other-{id}"))
                        .w_full()
                        .min_h(size::TARGET)
                        .pr(8.0)
                        .gap(12.0)
                        .center_y()
                        .child(row().grow(1.0).min_w(0.0).child(go))
                        .child(value.max_w(128.0))
                });
                let rule = el().w_full().h(1.0).fill(t.border).a11y_hidden();
                body = body.child(
                    col().key("others").w_full().pt(8.0).gap(2.0).child(rule).child(head).children(lines),
                );
            }
            popover = popover.child(body);
        }
        let sign = popover.build(&look.theme.kit, layer);
        if quiet { sign.group_opacity(0.0, 1.0) } else { sign }
    }
}
