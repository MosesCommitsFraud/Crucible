//! How new worktrees of a project are made ready: agreeing to what the project says, changing it, and what to do
//! when it fails.

use crucible_kit::{Button, Kind, Look, button};
use crucible_proto::{
    Command, Delivery, FoundSetup, ItemKind, Project, ProjectId, Thread, ThreadState, TurnId, WorktreeSetup,
};
use crucible_theme::{font, icons, size};
use rune::{Color, El, ScrollSpec, TextEdit, Tx, col, row, spacer, text};
use rune_kit::{Dialog, TextArea, TextInput};

use crate::app::App;
use crate::emblem::emblem;
use crate::settings;

/// What the project's folder says about it.
#[derive(Clone, Debug, Default)]
pub struct Known {
    pub setup: Option<WorktreeSetup>,
    /// What another program has for the same, as long as there is nothing for Crucible.
    pub found: Option<FoundSetup>,
}

/// The setup of a project while the user changes it.
pub struct Preparing {
    pub project: ProjectId,
    setup: TextEdit,
    /// One file in each line.
    copy: TextEdit,
    cleanup: TextEdit,
    /// What it was filled with.
    before: WorktreeSetup,
}

impl Preparing {
    fn new(project: ProjectId, setup: WorktreeSetup) -> Self {
        Self {
            project,
            setup: TextEdit::new(&setup.setup),
            copy: TextEdit::new(setup.copy.join("\n")),
            cleanup: TextEdit::new(&setup.cleanup),
            before: setup,
        }
    }

    #[cfg(test)]
    pub fn set(&mut self, command: &str) {
        self.setup = TextEdit::new(command);
    }

    fn read(&self) -> WorktreeSetup {
        let files = self.copy.text.lines().map(str::trim).filter(|it| !it.is_empty());
        WorktreeSetup {
            setup: self.setup.text.trim().to_owned(),
            copy: files.map(str::to_owned).collect(),
            cleanup: self.cleanup.text.trim().to_owned(),
        }
    }
}

impl App {
    /// What a new worktree would be made ready with, as long as the user has not decided about it.
    pub fn undecided(&self) -> Option<(&Project, &WorktreeSetup)> {
        let apart = self.origin.is_some() || self.apart && self.repository().is_some();
        let project = self.state.projects.get(&self.project()?).filter(|it| it.trusted)?;
        let setup = self.setups.get(&project.id)?.setup.as_ref()?;
        let decided = project.setup.as_ref() == Some(setup) || self.declined.get(&project.id) == Some(setup);
        (self.open.is_none() && apart && !decided).then_some((project, setup))
    }

    pub fn setup_known(&mut self, project: ProjectId, known: Known) {
        if let Some(preparing) = self.preparing.as_mut().filter(|it| it.project == project)
            && preparing.read() == preparing.before
        {
            *preparing = Preparing::new(project, known.setup.clone().unwrap_or_default());
        }
        self.setups.insert(project, known);
    }

    pub fn edit_setup(&mut self, project: ProjectId, tx: &mut Tx) {
        let Some(known) = self.state.projects.get(&project) else { return };
        let said = self.setups.get(&project).map_or(known.setup.as_ref(), |it| it.setup.as_ref());
        self.preparing = Some(Preparing::new(project, said.cloned().unwrap_or_default()));
        tx.focus_when_shown("setup", false);
        if let Some(link) = &self.link {
            link.setup(project);
        }
    }

    fn save_setup(&mut self) {
        let trusted = |it: &Preparing| self.state.projects.get(&it.project).is_some_and(|it| it.trusted);
        if !self.preparing.as_ref().is_some_and(trusted) {
            return;
        }
        if let (Some(preparing), Some(link)) = (self.preparing.take(), &self.link) {
            link.save_setup(preparing.project, preparing.read());
        }
    }

    /// Sends the message again whose worktree could not be made ready, perhaps without making it ready.
    pub fn retry(&mut self, turn: TurnId, without: bool) {
        let Some(thread) = self.open else { return };
        let said = self.chat.items().iter().filter(|it| it.turn == turn).find_map(|it| match &it.kind {
            ItemKind::User { text, attachments } => Some((text.clone(), attachments.clone())),
            _ => None,
        });
        let (Some((text, attachments)), Some(link)) = (said, &self.link) else { return };
        let again = Command::Send { thread, text, attachments, delivery: Delivery::Queue };
        if without {
            link.skip_setup(thread, again);
        } else {
            self.run(again);
        }
    }
}

/// Asked before the first worktree, and again whenever the project says something else.
pub fn card(project: &Project, new: &WorktreeSetup, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let (id, agreed, declined) = (project.id, new.clone(), new.clone());
    let nothing = WorktreeSetup::default();
    let old = project.setup.as_ref().unwrap_or(&nothing);
    let lines = |old: &[String], new: &[String]| -> Vec<(Option<bool>, String)> {
        let gone = old.iter().filter(|it| project.setup.is_some() && !new.contains(it));
        let there = new.iter().map(|it| ((project.setup.is_some() && !old.contains(it)).then_some(true), it));
        gone.map(|it| (Some(false), it)).chain(there).map(|it| (it.0, it.1.clone())).collect()
    };
    let one = |it: &String| if it.is_empty() { Vec::new() } else { vec![it.clone()] };
    let parts = [
        ("setup", texts.setup_after, lines(&one(&old.setup), &one(&new.setup))),
        ("copy", texts.setup_copy, lines(&old.copy, &new.copy)),
        ("cleanup", texts.setup_before_removal, lines(&one(&old.cleanup), &one(&new.cleanup))),
    ];
    let parts = parts.into_iter().filter(|it| !it.2.is_empty()).map(|(key, name, lines)| {
        let line = |(changed, said): (Option<bool>, String)| {
            let (sign, color): (_, Color) = match changed {
                Some(true) => ("+ ", theme.added),
                Some(false) => ("− ", theme.removed),
                None => ("", theme.text),
            };
            text(format!("{sign}{said}")).font(font::CODE).color(color).wrap().wrap_anywhere()
        };
        let name = text(name).font(font::SMALL).color(theme.muted).wrap();
        row()
            .key(key)
            .w_full()
            .gap(12.0)
            .child(row().w(120.0).pt(1.0).child(name))
            .child(col().grow(1.0).min_w(0.0).gap(2.0).children(lines.into_iter().map(line)))
    });
    let decline = move |app: &mut App| {
        app.declined.insert(id, declined.clone());
    };
    let agree = move |app: &mut App| app.run(Command::AgreeToSetup { project: id, setup: agreed.clone() });
    col()
        .key("setup-card")
        .w_full()
        .gap(10.0)
        .padding(14.0)
        .radius(size::MESSAGE_RADIUS)
        .border(1.0, theme.line)
        .child(
            text(if project.setup.is_some() { texts.setup_changed } else { texts.setup_ask })
                .font(font::UI_MEDIUM)
                .color(theme.text)
                .wrap(),
        )
        .child(
            col()
                .key("what")
                .w_full()
                .px(12.0)
                .py(10.0)
                .gap(10.0)
                .radius(size::CONTROL_RADIUS)
                .fill(theme.code)
                .children(parts),
        )
        .child(text(texts.setup_ask_detail).font(font::UI).color(theme.muted).wrap())
        .child(
            row()
                .key("actions")
                .w_full()
                .gap(8.0)
                .justify_end()
                .child(button(look, texts.setup_without, false, true, decline).key("setup-no"))
                .child(button(look, texts.setup_allow, true, true, agree).key("setup-yes")),
        )
}

pub fn dialog(app: &App, look: &Look, layer: &mut Vec<El>) {
    let Some(preparing) = &app.preparing else { return };
    let (theme, texts) = (&look.theme, look.texts);
    let Some(project) = app.state.projects.get(&preparing.project) else { return };
    let field = |key: &'static str, name: &str, hint: &str, input: El| {
        col()
            .key(format!("{key}-field"))
            .w_full()
            .gap(6.0)
            .child(text(name.to_owned()).font(font::UI_MEDIUM).color(theme.text))
            .child(input.key(key))
            .child(text(hint.to_owned()).key("hint").font(font::SMALL).color(theme.muted).wrap())
    };
    let command = |edit: &TextEdit, name: &str, example: &str, part: fn(&mut Preparing) -> &mut TextEdit| {
        TextInput::new(edit)
            .label(name)
            .placeholder(example)
            .width(None)
            .on_edit(move |app: &mut App| edited(app, part))
            .on_submit(|app: &mut App, _| app.save_setup())
            .build(&theme.kit)
    };
    let files = TextArea::new(&preparing.copy)
        .label(texts.setup_copy)
        .placeholder(".env")
        .auto_grow(2, 6)
        .width(None)
        .on_edit(|app: &mut App| edited(app, |it| &mut it.copy))
        .build(&theme.kit);
    let found = app.setups.get(&preparing.project).and_then(|it| it.found.as_ref());
    let offer = found.filter(|_| preparing.read().is_empty()).map(|found| {
        let (id, setup) = (preparing.project, found.setup.clone());
        let take = move |app: &mut App| {
            // Still to be saved, so it counts as changed.
            let before = WorktreeSetup::default();
            app.preparing = Some(Preparing { before, ..Preparing::new(id, setup.clone()) });
        };
        row()
            .key("found")
            .w_full()
            .gap(12.0)
            .px(12.0)
            .py(8.0)
            .center_y()
            .radius(size::CONTROL_RADIUS)
            .fill(theme.code)
            .child(
                text(texts.setup_found.replace("{}", &found.file))
                    .font(font::UI)
                    .color(theme.text)
                    .wrap()
                    .wrap_anywhere()
                    .grow(1.0)
                    .shrink(),
            )
            .child(button(look, texts.setup_take, false, true, take).key("take"))
    });
    let close = |app: &mut App| app.preparing = None;
    let buttons = row()
        .key("buttons")
        .w_full()
        .gap(8.0)
        .child(spacer())
        .child(button(look, texts.cancel, false, true, close).key("cancel"))
        .child(button(look, texts.save, true, project.trusted, App::save_setup).key("act"));
    let (setup, cleanup) = (texts.setup_after, texts.setup_before_removal);
    // A low window has less room than they take. They scroll then, and the buttons stay in sight.
    let fields = col()
        .key("fields")
        .w_full()
        .min_h(0.0)
        .shrink()
        .gap(16.0)
        .scroll(ScrollSpec::default())
        .child(text(texts.setup_detail).key("why").font(font::UI).color(theme.muted).wrap())
        .children(offer)
        .child(field(
            "setup",
            setup,
            texts.setup_after_hint,
            command(&preparing.setup, setup, "cargo fetch", |it| &mut it.setup),
        ))
        .child(field("copy", texts.setup_copy, texts.setup_copy_hint, files))
        .child(field(
            "cleanup",
            cleanup,
            texts.setup_before_removal_hint,
            command(&preparing.cleanup, cleanup, "docker compose down", |it| &mut it.cleanup),
        ));
    let body = col().w_full().min_h(0.0).shrink().gap(16.0).child(fields).child(buttons);
    Dialog::new("setup-dialog", format!("{}: {}", texts.worktree_setup, project.name))
        .layer_margin(size::DIALOG_MARGIN)
        .open(true)
        .width(560.0)
        .fit()
        .body_padded(true)
        .on_close(close)
        .child(body)
        .build(&theme.kit, layer);
}

fn edited(app: &mut App, part: fn(&mut Preparing) -> &mut TextEdit) -> &mut TextEdit {
    match app.preparing.as_mut() {
        Some(it) => part(it),
        None => &mut app.list.search,
    }
}

/// The settings page about projects.
pub fn page(app: &App, look: &Look) -> Vec<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let projects = crate::overview::projects(app);
    if projects.is_empty() {
        return vec![text(texts.first_project).key("none").font(font::UI).color(theme.muted).wrap()];
    }
    let rows = projects.into_iter().map(|project| {
        let id = project.id;
        let edit_actions = move |app: &mut App, tx: &mut Tx| app.edit_actions(id, tx);
        let edit_setup = move |app: &mut App, tx: &mut Tx| app.edit_setup(id, tx);
        let about = settings::line(look, &project.name, Some(&project.root));
        let actions = button(look, texts.actions, false, true, edit_actions).key("edit-actions");
        let setup = button(look, texts.worktree_setup, false, project.trusted, edit_setup).key("edit-setup");
        let sign =
            |glyph, label, key: &str| (Button::sign(glyph, label).kind(Kind::GhostMuted), key.to_owned());
        let distrust = project.trusted.then(|| {
            let (button, key) = sign(&icons::SHIELD_OFF, texts.distrust, "distrust");
            button.build(look, move |app: &mut App| app.distrust(id)).key(key)
        });
        // The threads in it would have nowhere to be.
        let used = |it: &Thread| it.project == Some(id) && it.state != ThreadState::Archived;
        let empty = !app.state.threads.values().any(used);
        let (remove, key) = sign(&icons::X, texts.remove_project, "remove");
        let remove = remove.enabled(empty).build(look, move |app: &mut App| app.remove_project(id)).key(key);
        let buttons = row().key("buttons").pr(16.0).gap(8.0).center_y().child(actions).child(setup);
        let buttons = buttons.children(distrust).child(remove);
        settings::led(emblem(app, project, look, 22.0), about).key(id.to_string()).child(buttons)
    });
    vec![settings::group(look, "all", None, rows.collect())]
}
