//! The page about projects: all of them in a list, or what one is called, how it looks and what belongs to it. The
//! measures are those of DevBench, see THIRD_PARTY_NOTICES.md.

use crucible_kit::{Button, Kind, Look, Size, empty_page, ground};
use crucible_proto::{Command, Project, ProjectAction, ProjectIcon, ProjectId};
use crucible_theme::{HUES, font, icons, size};
use rune::{Color, Cursor, El, TextEdit, TextStyle, Tx, col, icon, row, text};
use rune_kit::{ControlSize, Menu, MenuItem, Placement, Switch, TextInput};

use super::lines::{line_with, put_back};
use super::{agreed, checkouts, group, line, lines, scope, starts, tracked};
use crate::actions::{said_keys, view::glyph};
use crate::app::App;
use crate::emblem::emblem;
use crate::others::Thing;
use crate::picker::Wish;

/// Between two parts. The other pages have a little more.
const APART: f32 = 24.0;
/// Between the parts below what can be chosen.
const BELOW: f32 = 16.0;
/// Of the field with the name.
const NAME: f32 = 256.0;
/// Of the menu with what a project's file offers.
const OFFERED: f32 = 320.0;

impl App {
    /// The name of the project shown, as long as nobody is changing it here.
    pub fn name_known(&mut self) {
        if !self.project_name.focused {
            let name = self.scope().map(|it| self.state.projects[&it].name.clone());
            self.project_name = TextEdit::new(name.unwrap_or_default());
        }
    }

    fn keep_name(&mut self) {
        let Some(project) = self.scope() else { return };
        let name = self.project_name.text.trim().to_owned();
        let known = &self.state.projects[&project].name;
        if name.is_empty() {
            self.project_name = TextEdit::new(known.clone());
        } else if name != *known {
            self.run(Command::RenameProject { project, name });
        }
    }
}

pub fn page(app: &App, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let projects = crate::overview::projects(app);
    let add = Button::new(texts.add_project).glyph(&icons::FOLDER_PLUS).kind(Kind::Outline).size(Size::Sm);
    let add = add.build(look, |app: &mut App, tx: &mut Tx| app.add_project_from(tx)).key("add");
    if projects.is_empty() {
        let none =
            empty_page(look, &icons::FOLDER_OPEN, texts.no_projects_here, texts.first_project, Some(add));
        return vec![none.key("none").pb(BELOW), import(look)];
    }
    let sentence = scope::sentence(app, look, layer).pb(APART);
    if let Some(project) = app.scope().and_then(|it| app.state.projects.get(&it)) {
        return one(app, project, look, layer, sentence);
    }
    let rows = projects.into_iter().map(|project| {
        let id = project.id;
        let path = text(project.root.clone()).font(font::SMALL).color(t.muted_foreground);
        let name = text(project.name.clone()).font(font::UI_MEDIUM).color(t.foreground);
        let about = row().grow(1.0).min_w(0.0).gap(8.0).center_y();
        let about = about.child(name.truncate().shrink()).child(path.truncate().shrink());
        let arrow = icon(&icons::CHEVRON_RIGHT, size::ICON).color(t.muted_foreground).a11y_hidden();
        row()
            .key(id.to_string())
            .w_full()
            .px(16.0)
            .py(12.0)
            .gap(12.0)
            .center_y()
            .cursor(Cursor::Pointer)
            .hover(t.accent.alpha(t.accent.a * 0.5))
            .role("button")
            .label(project.name.clone())
            .focusable(true)
            .no_focus_ring()
            .focus_highlight(t.accent)
            .child(emblem(app, project, look, size::ICON))
            .child(about)
            .child(arrow)
            .on_press(move |app: &mut App| app.show_scope(Some(id)))
    });
    let list = group(look, "all", Some(texts.your_projects), rows.collect());
    let (title, words) = (texts.choose_project, texts.choose_to_manage);
    let choose =
        empty_page(look, &icons::FOLDER_OPEN, title, words, Some(add)).key("choose").pt(8.0).pb(BELOW);
    let shared = group(look, "all-actions", Some(texts.all_actions), actions(app, None, look, layer));
    vec![sentence, choose, import(look).pb(BELOW), list.pb(BELOW), shared]
}

/// Leads back to the page of the first start.
fn import(look: &Look) -> El {
    let texts = look.texts;
    let open = Button::new(texts.open_page).kind(Kind::Outline).size(Size::Sm).said(texts.import_projects);
    let open = open.build(look, |app: &mut App| app.start_again_with(true));
    let import = line(look, texts.import_projects, None).key("projects").child(open.key("open"));
    group(look, "import", None, vec![import])
}

fn one(app: &App, project: &Project, look: &Look, layer: &mut Vec<El>, sentence: El) -> Vec<El> {
    let texts = look.texts;
    let threads = vec![starts::model(app, Wish::Start, look, layer), starts::apart(app, look, layer)];
    let about = vec![
        name(app, look),
        picture(app, project, look),
        pin(app, project, look),
        archive(app, project, look),
    ];
    let groups = [
        group(look, "about-project", None, about),
        group(look, "new-threads", Some(texts.new_threads), threads),
        group(look, "own-actions", Some(texts.actions), actions(app, Some(project), look, layer)),
        tracked::section(app, project, look),
        group(
            look,
            "worktrees",
            Some(texts.worktrees),
            vec![worktrees(project, look)].into_iter().chain(agreed::commands(app, project, look)).collect(),
        ),
        group(look, "checkouts", Some(texts.checkouts), checkouts::rows(app, project, look, layer)),
        group(look, "danger", Some(texts.danger), danger(app, project, look)),
    ];
    [sentence, hint(look)].into_iter().chain(groups.map(|it| it.pb(APART))).collect()
}

/// Where the other settings of the project are.
fn hint(look: &Look) -> El {
    row().key("hint").w_full().pb(APART).child(lines::hint(look, look.texts.other_pages))
}

fn name(app: &App, look: &Look) -> El {
    let texts = look.texts;
    let field = TextInput::new(&app.project_name)
        .label(texts.project_name)
        .on_edit(|app: &mut App| &mut app.project_name)
        .on_submit(|app: &mut App, _| app.keep_name())
        .build(&look.theme.kit)
        .key("project-name")
        .w(NAME)
        .h(28.0)
        .fill(ground(look))
        .border(1.0, look.theme.t.input);
    // What was typed counts as soon as one is somewhere else.
    let field =
        row().key("field").child(field).on_focus_within_change(|app: &mut App, within, _: &mut Tx| {
            if !within {
                app.keep_name();
            }
        });
    line(look, texts.name, Some(texts.project_name_detail)).key("name").child(field)
}

fn picture(app: &App, project: &Project, look: &Look) -> El {
    let (id, texts) = (project.id, look.texts);
    let hue = |color: &str| {
        let at = HUES.iter().position(|it| it.0 == color).unwrap_or(0);
        texts.hue_names.split(',').nth(at).unwrap_or_default().to_owned()
    };
    let said = match &project.icon {
        None => texts.chosen_by_itself.to_owned(),
        Some(ProjectIcon::Icon { name, color }) => format!("{name} · {}", hue(color)),
        Some(ProjectIcon::Letters { text, color }) => format!("{text} · {}", hue(color)),
        Some(ProjectIcon::Emoji { emoji }) => emoji.clone(),
        Some(ProjectIcon::File { path }) => path.clone(),
    };
    let back = move |app: &mut App, _: &mut Tx| app.run(Command::SetIcon { project: id, icon: None });
    let reset = project.icon.is_some().then(|| put_back(look, back));
    let outline = |name| Button::new(name).kind(Kind::Outline).size(Size::Sm);
    let choose = outline(texts.choose_icon).build(look, |app: &mut App, tx: &mut Tx| app.pick_icon(tx));
    // Only from this computer: another one cannot be looked through from here.
    let file = app
        .others
        .homes
        .of(Thing::Project(id))
        .is_none()
        .then(|| {
            outline(texts.choose_file)
                .build(look, move |app: &mut App, tx: &mut Tx| app.choose_picture(id, tx))
        })
        .map(|it| it.key("choose-file"));
    let fields = row().key("fields").gap(8.0).center_y().child(emblem(app, project, look, 24.0));
    let fields = fields.child(choose.key("choose-icon")).children(file);
    line_with(look, texts.project_icon, Some(&said), reset).key("icon").child(fields)
}

fn pin(app: &App, project: &Project, look: &Look) -> El {
    let (id, on) = (project.id, app.is_pinned(project.id));
    let switch = Switch::new(on)
        .key("choice")
        .label(look.texts.pin)
        .hide_label()
        .control_size(ControlSize::Regular)
        .on_toggle(move |app: &mut App| {
            app.run_for_alike(id, |project| Command::PinProject { project, pinned: !on });
        })
        .build(&look.theme.kit)
        .min_h(size::TARGET)
        .center_y();
    line(look, look.texts.pin, Some(look.texts.pin_project_detail)).key("pin").child(switch)
}

fn archive(app: &App, project: &Project, look: &Look) -> El {
    let (texts, id) = (look.texts, project.id);
    // It is offered as long as one of them is.
    let archived = app.alike(id).iter().all(|it| it.archived);
    let (detail, act) = if archived {
        (texts.project_archived_detail, texts.unarchive)
    } else {
        (texts.archive_project_detail, texts.archive)
    };
    let act = Button::new(act)
        .kind(Kind::Outline)
        .size(Size::Sm)
        .build(look, move |app: &mut App| {
            app.run_for_alike(id, |project| Command::ArchiveProject { project, archived: !archived });
        })
        .key("archive");
    line(look, texts.archive, Some(detail)).key("archiving").child(act)
}

/// Those of a project, or without one those for all projects.
fn actions(app: &App, project: Option<&Project>, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let (t, texts, id) = (&look.theme.t, look.texts, project.map(|it| it.id));
    let shown = project.map_or(&app.state.defaults.actions[..], |it| app.actions_of(it));
    let own = project.is_some_and(Project::has_own_actions);
    let about = match project {
        None => texts.all_actions_about,
        Some(_) if !own && !shown.is_empty() => texts.actions_shared,
        Some(_) => texts.actions_about,
    };
    // Back to those for all projects.
    let reset = project.filter(|_| own).map(|it| {
        let project = it.id;
        put_back(look, move |app, _| app.run(Command::ShareActions { project }))
    });
    let add = Button::new(texts.add_action)
        .kind(Kind::Outline)
        .size(Size::Xs)
        .glyph(&icons::PLUS)
        .build(look, move |app: &mut App, tx: &mut Tx| app.edit_action(id, None, tx))
        .key("add-action");
    let offered = project.and_then(|it| offered(app, it, look, layer));
    let buttons = row().key("buttons").gap(6.0).center_y().children(offered).child(add);
    let head = line_with(look, texts.actions, Some(about), reset).key("head").child(buttons);
    let invalid = project.filter(|it| app.declared.get(&it.id).is_some_and(Option::is_none)).map(|_| {
        line(look, texts.actions_file_invalid, Some(texts.actions_file_invalid_detail))
            .key("invalid")
            .role("alert")
            .child(icon(&icons::TRIANGLE_ALERT, size::ICON).color(t.warning_foreground).a11y_hidden())
    });
    let none = shown.is_empty().then(|| {
        let said = text(texts.no_actions).font(font::UI).color(t.muted_foreground);
        row().key("none").w_full().px(16.0).py(8.0).child(said)
    });
    let all = shown.iter().enumerate().map(|(at, it)| action(id, at, it, look));
    [head].into_iter().chain(none).chain(all).chain(invalid).collect()
}

/// What the project's file offers and is not there yet.
fn offered(app: &App, project: &Project, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    let (t, texts, id) = (&look.theme.t, look.texts, project.id);
    let offered = app.offered_actions(project);
    if offered.is_empty() {
        return None;
    }
    let trigger = Button::new(texts.import_actions)
        .kind(Kind::Ghost)
        .size(Size::Xs)
        .face(look)
        .child(icon(&icons::CHEVRON_DOWN, 14.0).a11y_hidden());
    let about = col()
        .key("about")
        .w_full()
        .px(8.0)
        .pt(6.0)
        .pb(8.0)
        .gap(4.0)
        .child(text(texts.from_actions_file).font(font::SMALL_MEDIUM).color(t.muted_foreground))
        .child(text(texts.from_actions_file_why).font(font::SMALL).color(t.muted_foreground).wrap());
    let menu = Menu::new("offered-actions")
        .label(texts.import_actions)
        .trigger(trigger)
        .open_state(&app.offered_menu, |app: &mut App| &mut app.offered_menu)
        .placement(Placement::BottomEnd)
        .gutter(4.0)
        .min_width(OFFERED)
        .max_width(OFFERED)
        .custom(about);
    let menu = offered.into_iter().enumerate().fold(menu, |menu, (at, it)| {
        let taken = it.clone();
        // A command of several lines is shown in full in the dialog.
        let command = match it.command.trim().split_once('\n') {
            Some((first, _)) => format!("{} …", first.trim_end()),
            None => it.command.trim().to_owned(),
        };
        let sign = icon(glyph(it.sign), size::ICON).color(t.muted_foreground).a11y_hidden();
        let item = MenuItem::new(it.name.clone()).key(format!("offered-{at}")).lead(sign);
        menu.item(item.description(command).on_select_tx(move |app: &mut App, tx: &mut Tx| {
            app.take_action(id, taken.clone(), tx);
        }))
    });
    Some(menu.build(&look.theme.kit, layer))
}

/// One of them, with what it does by itself. The button to change it is seen once the pointer is on the line.
fn action(project: Option<ProjectId>, at: usize, action: &ProjectAction, look: &Look) -> El {
    const COMMAND: TextStyle = TextStyle { size: 12.0, line_height: 18.0, ..font::CODE };
    let (t, texts) = (&look.theme.t, look.texts);
    let sign = icon(glyph(action.sign), size::ICON).color(t.muted_foreground).a11y_hidden();
    let name = text(action.name.clone()).font(font::UI_MEDIUM).color(t.foreground).truncate();
    let badge = |on: bool, said: &str| {
        on.then(|| {
            row()
                .key(said.to_owned())
                .px(6.0)
                .py(1.0)
                .radius(4.0)
                .border(1.0, t.border.alpha(t.border.a * 0.6))
                .child(text(said.to_owned()).font(font::TINY).color(t.muted_foreground))
        })
    };
    let badges = [
        badge(action.on_worktree, texts.action_is_setup),
        badge(action.on_settle, texts.action_is_last),
        badge(!action.page.is_empty(), texts.action_has_page),
    ];
    let name = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(sign)
        .child(name.min_w(0.0).shrink())
        .children(badges.into_iter().flatten());
    let command = text(action.command.clone()).font(COMMAND).color(t.muted_foreground).truncate();
    let keys = said_keys(at, action, texts).map(|it| text(it).font(font::SMALL).color(t.muted_foreground));
    let edit = Button::sign(&icons::SETTINGS, &texts.edit_named.replacen("{}", &action.name, 1))
        .kind(Kind::GhostMuted)
        .sign_size(14.0)
        .build(look, move |app: &mut App, tx: &mut Tx| app.edit_action(project, Some(at), tx))
        .key("edit")
        .group_opacity(0.0, 1.0);
    row()
        .key(format!("action-{at}"))
        .w_full()
        .px(16.0)
        .py(8.0)
        .gap(12.0)
        .center_y()
        .hover_group()
        .child(col().grow(1.0).min_w(0.0).gap(4.0).child(name).child(command))
        .children(keys)
        .child(edit)
}

fn worktrees(project: &Project, look: &Look) -> El {
    let (texts, id) = (look.texts, project.id);
    let edit = Button::new(texts.edit)
        .kind(Kind::Outline)
        .size(Size::Sm)
        .enabled(project.trusted)
        .build(look, move |app: &mut App, tx: &mut Tx| app.edit_setup(id, tx))
        .key("edit-setup");
    line(look, texts.worktree_setup, Some(texts.setup_detail)).key("setup").child(edit)
}

fn danger(app: &App, project: &Project, look: &Look) -> Vec<El> {
    let (texts, id) = (look.texts, project.id);
    let red = |name| Button::new(name).kind(Kind::DestructiveOutline).size(Size::Sm);
    let distrust = project.trusted.then(|| {
        let act = red(texts.distrust).build(look, move |app: &mut App| app.distrust(id)).key("distrust");
        line(look, texts.distrust, Some(texts.distrust_detail)).key("trust").child(act)
    });
    let empty = app.is_empty(id);
    let detail = if empty { texts.remove_project_detail } else { texts.remove_project_used };
    let remove = red(texts.drop_project)
        .glyph(&icons::TRASH_2)
        .enabled(empty)
        .build(look, move |app: &mut App| app.remove_project(id))
        .key("remove");
    let remove = line(look, texts.drop_project, Some(detail)).key("removing").child(remove);
    distrust.into_iter().chain([remove]).collect()
}

/// A colour a little behind its own, for the rim of something chosen.
pub(super) fn rim(color: Color) -> Color {
    color.alpha(color.a * 0.64)
}
