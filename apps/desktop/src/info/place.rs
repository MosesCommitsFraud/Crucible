//! Where a thread works or will work, in which program its folder is opened, and the scripts of its project.

use crucible_kit::Look;
use crucible_proto::ProjectAction;
use crucible_theme::{font, icons, programs, size};
use rune::{El, Icon, Key, KeyEvent, Tx, col, el, icon, row, spacer, text};
use rune_kit::{Menu, MenuEntry, MenuItem, Placement, Popover};

use super::face::Program;
use super::lines::{
    LABEL, bare, item, line, more, opens, pressed, quiet, select, sign, signed, small, split, title, wide,
};
use crate::actions::{said_keys, view::glyph};
use crate::app::App;
use crate::files::EditorKind;
use crate::shortcuts::Shortcut;
use crate::workspace;

/// The sign of the computer is larger than the others, and its words begin where theirs do.
const COMPUTER: f32 = 18.0;

/// The computer, and whether the folder is that of the project or a worktree. `both` leaves the end of the line to
/// others.
fn environment(app: &App, both: bool, look: &Look, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let home = app.elsewhere().map(|it| it.address.clone());
    let chosen = crate::run_on::chosen(app, texts);
    let (glyph, name) = chosen.unwrap_or_else(|| (app.picture_of(&home), app.name_of(&home)));
    let computer = icon(glyph, COMPUTER).key("sign").color(t.muted_foreground).a11y_hidden();
    let place =
        |glyph: &'static Icon| icon(glyph, size::ICON).key("place").color(t.muted_foreground).a11y_hidden();
    let line = |ink| {
        let name = text(name.clone()).key("said").font(LABEL).color(ink).truncate().shrink();
        bare(computer).px(9.0).gap(9.0).child(name).child(spacer())
    };
    if let Some(thread) = app.thread() {
        let own = thread.branch.is_some();
        let folder = thread.workdir.clone();
        let short = folder.rsplit(['/', '\\']).next().unwrap_or(&folder);
        let said = texts.run_context.replacen("{}", &format!("{name}, {short}"), 1);
        return line(if look.theme.dark { t.muted_foreground } else { super::lines::ink(look) })
            .key("environment")
            .child(place(workspace::sign(own)))
            .role("group")
            .label(said)
            .help(folder)
            .on_secondary_press(|app: &mut App, at, _| app.details.path = Some(at));
    }
    if !workspace::has_choice(app) {
        return line(super::lines::ink(look)).key("environment");
    }
    let open = app.details.folders;
    let said = workspace::folder_words(app, look);
    let line = line(super::lines::ink(look)).child(place(workspace::now(app)));
    let label = texts.workspace.to_owned();
    let trigger = if both { opens(line, label, open, look) } else { select(line, label, open, look) };
    let trigger =
        trigger.description(said.clone()).help(said).expanded(open).on_press(|app: &mut App, tx: &mut Tx| {
            app.details.folders = !app.details.folders;
            tx.focus_when_shown(workspace::folder_key(app.apart), tx.focus_visible());
        });
    let mut popover = Popover::new("environment")
        .trigger(trigger)
        .label(texts.workspace)
        .open(open)
        .placement(Placement::BottomEnd)
        .boundary(crate::view::BELOW_BAR)
        .gutter(4.0)
        .padding(4.0)
        .width(wide(look))
        .on_key(|app: &mut App, key: &KeyEvent, _: &mut Tx| {
            key.key == Key::Escape && std::mem::take(&mut app.details.folders)
        })
        .on_close(|app: &mut App| app.details.folders = false);
    if open {
        let above = crate::run_on::list(app, look).map(|it| {
            let rule = el().key("rule").w_full().h(1.0).fill(t.border).a11y_hidden();
            col().key("above").w_full().child(it).child(row().w_full().py(4.0).child(rule))
        });
        popover = popover.child(col().w_full().children(above).child(workspace::folders(app, look)));
    }
    popover.build(&look.theme.kit, layer)
}

/// The menu with the path of the folder.
pub fn path_menu(app: &App, look: &Look, layer: &mut Vec<El>) {
    let (Some(at), Some(thread)) = (app.details.path, app.thread()) else { return };
    let folder = thread.workdir.clone();
    let copy = MenuItem::new(look.texts.copy_whole_path).key("copy").icon(&icons::COPY);
    rune_kit::context_menu("folder-path", rune::el(), Some(at))
        .label(look.texts.workspace)
        .on_close(|app: &mut App| app.details.path = None)
        .item(copy.on_select_tx(move |app: &mut App, tx: &mut Tx| {
            app.details.path = None;
            tx.copy(folder.clone());
        }))
        .build_overlay(&look.theme.kit, layer);
}

/// The sign a program is known by.
pub fn program(kind: EditorKind, side: f32, look: &Look) -> El {
    let ink = look.theme.t.foreground;
    let sign = match kind {
        EditorKind::Folder if cfg!(windows) => programs::explorer(side),
        EditorKind::Folder if cfg!(target_os = "macos") => programs::finder(side),
        EditorKind::Folder => icon(&icons::FOLDER_OPEN, side).color(ink).a11y_hidden(),
        EditorKind::Code => programs::code(side),
        EditorKind::Cursor => programs::cursor(side, look.theme.dark),
        EditorKind::Zed => programs::zed(side, ink),
        EditorKind::Sublime | EditorKind::Xcode => icon(&icons::CODE, side).color(ink).a11y_hidden(),
    };
    sign.key("sign")
}

fn face(it: &Program, look: &Look) -> El {
    match it {
        Program::Known(kind) => program(*kind, size::ICON, look),
        Program::Own(_) => sign(&icons::TERMINAL, look),
    }
}

fn name(it: &Program, look: &Look) -> String {
    match it {
        Program::Known(kind) => kind.name(look.texts).to_owned(),
        Program::Own(own) => own.name.clone(),
    }
}

/// Opens the folder in the program that was chosen last, or in any of them.
pub fn open_in(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    if app.settings.face.signs {
        return signs(app, look);
    }
    let now = app.usual_program();
    let said = look.texts.open_with.replacen("{}", &name(&now, look), 1);
    let main = pressed(signed(face(&now, look), &said, look), said, look)
        .on_press(|app: &mut App, tx: &mut Tx| app.open_folder(tx));
    let open = app.editor_menu.is_open();
    split("open", main, editors(app, more(look.texts.choose_editor, open, look), look, layer), open, look)
}

fn signs(app: &App, look: &Look) -> El {
    let signs = app.programs().into_iter().map(|it| {
        let said = look.texts.open_with.replacen("{}", &name(&it, look), 1);
        let sign = row().size(size::DETAIL, size::DETAIL).center().radius(size::CONTROL_RADIUS);
        pressed(sign.child(face(&it, look)), said.clone(), look)
            .key(format!("in-{}", name(&it, look)).to_lowercase())
            .help(said)
            .on_press(move |app: &mut App, tx: &mut Tx| app.open_folder_in(&it, tx))
    });
    // The sign of the first stands where those of the lines do.
    row().key("open").w_full().px(4.0).gap(2.0).flex_wrap().children(signs)
}

/// The same as two signs at the end of a line.
fn opens_beside(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let now = app.usual_program();
    let said = texts.open_with.replacen("{}", &name(&now, look), 1);
    let main = small(face(&now, look), &said, look)
        .key("main")
        .on_press(|app: &mut App, tx: &mut Tx| app.open_folder(tx));
    let open = app.editor_menu.is_open();
    let others = small(quiet(&icons::CHEVRON_DOWN, look), texts.choose_editor, look).expanded(open);
    let menu = editors(app, others, look, layer);
    row().key("open").center_y().child(main).child(menu)
}

/// The programs it can be opened in.
fn editors(app: &App, trigger: El, look: &Look, layer: &mut Vec<El>) -> El {
    let (now, texts) = (app.usual_program(), look.texts);
    let menu = Menu::new("open-with")
        .label(texts.choose_editor)
        .trigger(trigger)
        .open_state(&app.editor_menu, |app: &mut App| &mut app.editor_menu)
        .placement(Placement::BottomEnd)
        .gutter(4.0)
        .min_width(wide(look))
        .max_width(wide(look));
    let keys = app.shortcuts.said(Shortcut::OpenEditor, texts);
    let menu = app.programs().into_iter().fold(menu, |menu, it| {
        let key = match &it {
            Program::Known(kind) => format!("{kind:?}").to_lowercase(),
            Program::Own(own) => format!("own-{}", own.name),
        };
        let item = item(&name(&it, look), face(&it, look)).key(key);
        let item = match keys.clone().filter(|_| it == now) {
            Some(keys) => item.shortcut(keys),
            None => item,
        };
        menu.item(item.on_select(move |app: &mut App| app.take_program(&it)))
    });
    let shape =
        item(texts.customize, sign(&icons::SETTINGS, look)).key("shape").on_select(App::shape_details);
    menu.separator().item(shape).build(&look.theme.kit, layer)
}

/// Starts the first script of the project, with the others in a menu.
pub fn scripts(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let offered = offered(app, look);
    let first = app.actions().first();
    let main = match first {
        None => pressed(line(&icons::PLUS, texts.add_action, look), texts.add_action.into(), look)
            .on_press(|app: &mut App, tx: &mut Tx| app.edit_own_action(None, tx)),
        Some(first) => {
            let said = texts.run_script.replacen("{}", &first.name, 1);
            let face =
                bare(sign(glyph(first.sign), look)).child(title(&first.name, look).truncate().shrink());
            pressed(face, said, look)
                .help(first.command.clone())
                .on_press(|app: &mut App, tx: &mut Tx| app.run_action(0, tx))
        }
    };
    if first.is_none() && offered.is_empty() {
        return main.key("act");
    }
    let open = app.action_menu.is_open();
    let menu = Menu::new("actions")
        .label(texts.script_actions)
        .trigger(more(texts.script_actions, open, look))
        .open_state(&app.action_menu, |app: &mut App| &mut app.action_menu)
        .placement(Placement::BottomEnd)
        .gutter(4.0)
        .min_width(wide(look))
        .max_width(wide(look));
    let menu = app.actions().iter().enumerate().fold(menu, |menu, (at, it)| {
        let run = move |app: &mut App, tx: &mut Tx| app.run_action(at, tx);
        let item = item(&it.name, sign(glyph(it.sign), look)).key(format!("action-{at}"));
        let item = match said_keys(at, it, texts) {
            Some(keys) => item.shortcut(keys),
            None => item,
        };
        menu.item(item.on_select_tx(run))
    });
    let edited = app.actions().iter().enumerate().map(|(at, it)| {
        let item = item(&it.name, sign(glyph(it.sign), look)).key(format!("edit-{at}"));
        MenuEntry::item(
            item.on_select_tx(move |app: &mut App, tx: &mut Tx| app.edit_own_action(Some(at), tx)),
        )
    });
    let edit =
        item(texts.edit_actions, sign(&icons::SETTINGS, look)).key("edit").submenu_entries(edited.collect());
    let add = item(texts.add_action, sign(&icons::PLUS, look)).key("add");
    let menu = if first.is_some() { menu.item(edit) } else { menu };
    let menu = menu.item(add.on_select_tx(|app: &mut App, tx: &mut Tx| app.edit_own_action(None, tx)));
    let menu = if offered.is_empty() { menu } else { menu.custom(from_file(look)) };
    let menu = offered.into_iter().fold(menu, Menu::item).build(&look.theme.kit, layer);
    split("act", main, menu, open, look)
}

/// What the file of the project at hand offers. It is shown in full before it is taken over.
fn offered(app: &App, look: &Look) -> Vec<MenuItem> {
    let Some(project) = app.acts_in() else { return Vec::new() };
    let id = project.id;
    let one = |(at, it): (usize, &ProjectAction)| {
        let taken = it.clone();
        let item = item(&it.name, sign(glyph(it.sign), look)).key(format!("offered-{at}"));
        item.shortcut(look.texts.take_over_action)
            .on_select_tx(move |app: &mut App, tx: &mut Tx| app.take_action(id, taken.clone(), tx))
    };
    app.offered_actions(project).into_iter().enumerate().map(one).collect()
}

fn from_file(look: &Look) -> El {
    let said =
        text(look.texts.from_actions_file).font(font::SMALL_MEDIUM).color(look.theme.t.muted_foreground);
    row().key("from-file").w_full().px(8.0).pt(8.0).pb(4.0).child(said)
}

/// Where it works, and what can be said about that.
pub fn whereabouts(app: &App, both: bool, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let line = environment(app, both, look, layer).w(0.0).grow(1.0).min_w(0.0);
    let line = row().key("where").w_full().center_y().child(line);
    let line = line.children(both.then(|| opens_beside(app, look, layer)));
    std::iter::once(line).chain(crate::work_on::line(app, look, layer)).collect()
}
