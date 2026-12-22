//! Commands that the user keeps for a project, such as its tests. They run in a terminal of the thread at hand.

use crucible_kit::{Look, button, icon_button};
use crucible_proto::{Project, ProjectAction, ProjectId};
use crucible_theme::{font, icons};
use rune::{El, KeyEvent, Keybind, ScrollSpec, TextEdit, Tx, col, row, spacer, text};
use rune_kit::{Dialog, TextInput};

use crate::app::App;
use crate::terminals::Spot;

/// The actions of a project while the user changes them.
pub struct Editing {
    pub project: ProjectId,
    /// Their names and commands.
    pub rows: Vec<(TextEdit, TextEdit)>,
}

impl Editing {
    fn read(&self) -> Vec<ProjectAction> {
        let said = |it: &TextEdit| it.text.trim().to_owned();
        let all = self.rows.iter().map(|it| ProjectAction { name: said(&it.0), command: said(&it.1) });
        all.filter(|it| !it.name.is_empty() || !it.command.is_empty()).collect()
    }

    fn can_save(&self) -> bool {
        ProjectAction::are_usable(&self.read())
    }
}

impl App {
    /// The project of the thread at hand, or the one a new thread is written for.
    pub fn acts_in(&self) -> Option<&Project> {
        self.state.projects.get(&self.in_front()?)
    }

    pub fn actions(&self) -> &[ProjectAction] {
        self.acts_in().map_or(&[], |it| &it.actions)
    }

    pub fn run_action(&mut self, index: usize, tx: &mut Tx) {
        let Some(name) = self.actions().get(index).map(|it| it.name.clone()) else { return };
        if let Some(place) = self.terminal_place() {
            self.start_in(place, None, Some(name), Spot::Below, tx);
        }
    }

    /// The first nine have keys of their own. Those with Cmd or Ctrl belong to the threads.
    pub fn action_key(&mut self, key: &KeyEvent, tx: &mut Tx) -> bool {
        let digit = (1..=9).position(|it| Keybind::new(&action_keys(it)).matches_tx(key, tx));
        let Some(index) = digit.filter(|it| *it < self.actions().len()) else { return false };
        self.run_action(index, tx);
        true
    }

    pub fn edit_actions(&mut self, project: ProjectId, tx: &mut Tx) {
        let Some(known) = self.state.projects.get(&project) else { return };
        let mut rows: Vec<_> =
            known.actions.iter().map(|it| (TextEdit::new(&it.name), TextEdit::new(&it.command))).collect();
        if rows.is_empty() {
            rows.push(Default::default());
            tx.focus_when_shown("name-0", false);
        }
        self.editing = Some(Editing { project, rows });
    }

    /// From the thread at hand, `more` for another one.
    pub fn edit_own_actions(&mut self, more: bool, tx: &mut Tx) {
        let Some(project) = self.acts_in().map(|it| it.id) else { return };
        self.edit_actions(project, tx);
        if let Some(editing) = self.editing.as_mut().filter(|it| more && !it.read().is_empty()) {
            tx.focus_when_shown(format!("name-{}", editing.rows.len()), false);
            editing.rows.push(Default::default());
        }
    }

    fn save_actions(&mut self) {
        if let Some(editing) = self.editing.take_if(|it| it.can_save()) {
            self.set_actions(editing.project, editing.read());
        }
    }
}

pub fn action_keys(number: usize) -> String {
    let held = if cfg!(target_os = "macos") { "ctrl" } else { "alt" };
    format!("{held}+{number}")
}

pub fn dialog(app: &App, look: &Look, layer: &mut Vec<El>) {
    let Some(editing) = &app.editing else { return };
    let (theme, texts) = (&look.theme, look.texts);
    let field = |index: usize, command: bool, edit: &TextEdit| {
        let (label, key) =
            if command { (texts.action_command, "command") } else { (texts.action_name, "name") };
        TextInput::new(edit)
            .label(label)
            .placeholder(label)
            .width(None)
            .on_edit(move |app: &mut App| match app.editing.as_mut().and_then(|it| it.rows.get_mut(index)) {
                Some(row) if command => &mut row.1,
                Some(row) => &mut row.0,
                None => &mut app.list.search,
            })
            .on_submit(|app: &mut App, _| app.save_actions())
            .build(&theme.kit)
            .key(format!("{key}-{index}"))
    };
    let rows = editing.rows.iter().enumerate().map(|(index, (name, command))| {
        let remove =
            icon_button(look, &icons::X, texts.delete).key("remove").on_press(move |app: &mut App| {
                if let Some(editing) = app.editing.as_mut().filter(|it| index < it.rows.len()) {
                    editing.rows.remove(index);
                }
            });
        row()
            .key(format!("action-{index}"))
            .w_full()
            .gap(8.0)
            .center_y()
            .child(row().w(150.0).child(field(index, false, name)))
            .child(row().grow(1.0).min_w(0.0).child(field(index, true, command)))
            .child(remove)
    });
    let add = button(look, texts.add_action, false, true, |app: &mut App, tx: &mut Tx| {
        if let Some(editing) = &mut app.editing {
            tx.focus_when_shown(format!("name-{}", editing.rows.len()), false);
            editing.rows.push(Default::default());
        }
    });
    let close = |app: &mut App| app.editing = None;
    let buttons = row()
        .key("buttons")
        .w_full()
        .gap(8.0)
        .child(add.key("add"))
        .child(spacer())
        .child(button(look, texts.cancel, false, true, close).key("cancel"))
        .child(button(look, texts.save, true, editing.can_save(), App::save_actions).key("act"));
    let body = col()
        .w_full()
        .gap(16.0)
        .child(text(texts.actions_detail).key("why").font(font::UI).color(theme.muted).wrap())
        .child(col().key("list").w_full().max_h(280.0).gap(8.0).scroll(ScrollSpec::default()).children(rows))
        .child(buttons);
    Dialog::new("actions", texts.project_actions)
        .layer_margin(crucible_theme::size::DIALOG_MARGIN)
        .open(true)
        .width(620.0)
        .fit()
        .body_padded(true)
        .on_close(close)
        .child(body)
        .build(&theme.kit, layer);
}
