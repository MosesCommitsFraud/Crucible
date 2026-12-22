//! The page with every computer that threads can work on, as a map or as a list, and its dialogs.

use crucible_kit::{Button, Kind, Look, Segments, Size};
use crucible_theme::{font, icons};
use rune::{El, TextEdit, row, spacer, text};
use rune_kit::TextInput;

use super::{NAME, join, map, renew, row as line, shares};
use crate::app::App;
use crate::confirm::Confirm;
use crate::settings::{card, headed};
use crate::sheet::Sheet;

/// `room` is how wide the page is.
pub fn page(app: &App, look: &Look, room: f32, layer: &mut Vec<El>) -> Vec<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let listed = app.environments.kept.listed;
    let views = Segments::new(
        "shown-as",
        texts.environments_as,
        &[texts.as_map, texts.as_list],
        Some(usize::from(listed)),
    )
    .build(look, |app: &mut App, at, _| app.environments.kept.listed = at == 1);
    let add = Button::new(texts.add_environment)
        .kind(Kind::GhostMuted)
        .size(Size::Xs)
        .glyph(&icons::PLUS)
        .enabled(app.link.is_some())
        .build(look, App::add_machine)
        .key("add");
    let behind = app.all_behind();
    let renew = (!behind.is_empty()).then(|| {
        let button = Button::new(texts.update_all).kind(Kind::GhostMuted).size(Size::Xs);
        button.build(look, move |app: &mut App| app.ask_to_renew(behind.clone())).key("renew-all")
    });
    let head = row()
        .key("head")
        .w_full()
        .min_h(28.0)
        .px(16.0)
        .gap(4.0)
        .center_y()
        .child(text(texts.environments).key("title").font(font::SECTION).color(t.foreground))
        .child(views)
        .child(spacer())
        .children(renew)
        .child(add);
    let body = if listed {
        card(look, app.homes().iter().map(|it| line::line(app, it, look, layer)).collect())
    } else {
        map::card(app, look, room, layer)
    };
    let mut all = vec![headed("environments", head, body)];
    all.extend(shares::group(app, look, layer));
    all
}

pub fn dialogs(app: &App, look: &Look, layer: &mut Vec<El>) {
    let texts = look.texts;
    if let Some(joining) = &app.others.joining {
        join::join(joining, look, layer);
    }
    if let Some((_, name)) = &app.environments.renaming {
        rename(name, look, layer);
    }
    if let Some((address, restart)) = &app.others.powering {
        let working = app.working_on(address);
        let warning = (working > 0).then(|| {
            let said = text((texts.turns_broken_off)(working)).key("working").font(font::UI);
            said.color(look.theme.t.destructive_foreground).wrap()
        });
        let says = if *restart { texts.restart_machine } else { texts.shut_down_machine };
        Confirm {
            key: "power-machine",
            title: &format!("{says}: {}", app.name_of(&Some(address.clone()))),
            why: if *restart { texts.restart_why } else { texts.shut_down_why },
            lines: warning.into_iter().collect(),
            cancel: (texts.cancel, |app: &mut App| app.others.powering = None),
            act: Some((says, App::power)),
            harmless: working == 0,
        }
        .show(look, layer);
    }
    renew::dialog(app, look, layer);
    if let Some(address) = &app.others.removing {
        let title = texts.remove_environment_title.replacen("{}", &app.name_of(&Some(address.clone())), 1);
        Confirm {
            key: "remove-machine",
            title: &title,
            why: texts.remove_machine_why,
            lines: Vec::new(),
            cancel: (texts.cancel, |app: &mut App| app.others.removing = None),
            act: Some((texts.remove, App::leave_machine)),
            harmless: false,
        }
        .show(look, layer);
    }
}

fn rename(name: &TextEdit, look: &Look, layer: &mut Vec<El>) {
    const WIDTH: f32 = 448.0;
    let texts = look.texts;
    let field = TextInput::new(name)
        .label(texts.environment_name)
        .width(None)
        .on_edit(|app: &mut App| match &mut app.environments.renaming {
            Some((_, name)) => name,
            None => &mut app.list.search,
        })
        .on_submit(|app: &mut App, _| app.environment_renamed())
        .build(&look.theme.kit)
        .key(NAME);
    let back = |app: &mut App| app.environments.renaming = None;
    let cancel = Button::new(texts.cancel).kind(Kind::Outline).build(look, back).key("cancel");
    let save = Button::new(texts.save).kind(Kind::Main).build(look, App::environment_renamed).key("act");
    Sheet {
        key: "rename-environment",
        title: texts.rename_environment,
        why: texts.rename_environment_why,
        width: WIDTH,
        body: Some(field),
        buttons: vec![cancel, save],
        back,
    }
    .fill(|_, _, _| false, look, layer);
}
