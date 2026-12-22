//! What stands at the end of a project in the menu of projects: on which other computers it is, its settings and its
//! pin. After T3 Code, see THIRD_PARTY_NOTICES.md.

use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::{Command, Project, ProjectId};
use crucible_theme::icons;
use rune::{El, Icon, Tx, el, icon, row, spacer};

use crate::app::App;
use crate::handing::Home;
use crate::others::Thing;
use crate::settings::Page;

/// As large as the buttons, so that every line has its end at the same place.
const SIDE: f32 = 24.0;

impl App {
    pub(super) fn pin_in_scope(&mut self, project: ProjectId) {
        let pinned = !self.is_pinned(project);
        self.run_for_alike(project, |project| Command::PinProject { project, pinned });
    }

    pub(super) fn set_from_scope(&mut self, project: ProjectId) {
        self.list.scope = None;
        self.show_scope(Some(project));
        self.show_page(Page::Projects);
    }

    /// The other computers a project is on, and whether it is here as well. Only said where the projects are on
    /// more than one.
    fn elsewhere_of(&self, project: ProjectId) -> Option<(Vec<Home>, bool)> {
        let home = |it: &Project| self.home_of(Thing::Project(it.id));
        let mut homes = self.state.projects.values().map(home);
        let first = homes.next()?;
        if homes.all(|it| it == first) {
            return None;
        }
        let all: Vec<Home> = self.alike(project).into_iter().map(home).collect();
        let mut others: Vec<Home> = all.iter().filter(|it| it.is_some()).cloned().collect();
        others.sort_by_cached_key(|it| self.name_of(it));
        others.dedup();
        (!others.is_empty()).then_some((others, all.contains(&None)))
    }
}

/// The computer, right after the name.
pub(super) fn badge(app: &App, project: ProjectId, look: &Look) -> Option<El> {
    let (others, here) = app.elsewhere_of(project)?;
    let names: Vec<_> = others.iter().map(|it| app.name_of(it)).collect();
    let said = if here { look.texts.also_on } else { look.texts.only_on };
    let said = said.replacen("{}", &names.join(", "), 1);
    let glyph = icon(app.picture_of(&others[0]), 14.0).color(look.theme.t.muted_foreground);
    Some(row().key("badge").center_y().role("img").label(said.clone()).help(&said).child(glyph))
}

/// The settings only stand in the line that is pointed at, and so does the pin of one that is not pinned.
pub(super) fn acts(app: &App, project: &Project, pointed: bool, look: &Look) -> [El; 2] {
    let (id, texts) = (project.id, look.texts);
    let name = app.title_of(project);
    let settings = pointed.then(|| {
        let said = texts.project_settings_for.replacen("{}", &name, 1);
        button(&icons::SETTINGS, &said)
            .build(look, move |app: &mut App| app.set_from_scope(id))
            .key("settings")
    });
    let pinned = app.is_pinned(id);
    let pin = (pinned || pointed).then(|| {
        let said = if pinned { texts.unpin_it } else { texts.pin_it }.replacen("{}", &name, 1);
        // What it would do is shown once the pointer is on it.
        let off = pinned && app.list.scope.as_ref().is_some_and(|it| it.on_pin == Some(id));
        let glyph = if off { &icons::PIN_OFF } else { &icons::PIN };
        button(glyph, &said)
            .build(look, move |app: &mut App| app.pin_in_scope(id))
            .key("pin")
            .on_hover_change(move |app: &mut App, inside, _: &mut Tx| {
                if let Some(scope) = &mut app.list.scope {
                    scope.on_pin = inside.then_some(id);
                }
            })
    });
    let pin = pin.unwrap_or_else(|| el().key("no-pin").size(SIDE, SIDE));
    let acts = row().key("acts").center_y().children(settings).child(pin);
    [spacer().key("between"), acts]
}

fn button<'a>(glyph: &'static Icon, said: &'a str) -> Button<'a> {
    Button::sign(glyph, said).kind(Kind::GhostMuted).size(Size::Xs).sign_size(14.0).help(said)
}
