//! The menu of a project.

use crucible_kit::Look;
use crucible_proto::Command;
use crucible_theme::icons;
use rune::{El, el};
use rune_kit::context_menu;

use super::item;
use crate::app::App;
use crate::settings::Page;

pub fn project_menu(app: &App, look: &Look) -> Vec<El> {
    let texts = look.texts;
    let mut layer = Vec::new();
    let Some((id, at)) = app.list.project_menu else { return layer };
    let Some(project) = app.state.projects.get(&id) else { return layer };
    let root = project.root.clone();
    let new =
        item(look, &icons::SQUARE_PEN, texts.new_thread, "new").on_select_tx(move |app: &mut App, tx| {
            app.close_menu();
            app.new_thread(Some(app.starts_in(id)));
            app.write(tx);
        });
    let copy =
        item(look, &icons::COPY, texts.copy_path, "copy-path").on_select_tx(move |app: &mut App, tx| {
            app.close_menu();
            tx.copy(root.clone());
        });
    let pinned = app.is_pinned(id);
    let (glyph, name) =
        if pinned { (&icons::PIN_OFF, texts.unpin_project) } else { (&icons::PIN, texts.pin_project) };
    let pin = item(look, glyph, name, "pin").on_select(move |app: &mut App| {
        app.close_menu();
        app.run_for_alike(id, |project| Command::PinProject { project, pinned: !pinned });
    });
    let settings =
        item(look, &icons::SETTINGS, texts.project_settings, "settings").on_select(move |app: &mut App| {
            app.close_menu();
            app.show_scope(Some(id));
            app.show_page(Page::Projects);
        });
    let menu = context_menu("project-menu", el(), Some(at)).label(texts.more).on_close(App::close_menu);
    let area = crate::areas::choices(app, id, look);
    [new, copy, pin, area, settings]
        .into_iter()
        .fold(menu, |menu, it| menu.item(it))
        .build_overlay(&look.theme.kit, &mut layer);
    layer
}
