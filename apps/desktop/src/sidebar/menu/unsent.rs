//! The menu of a new thread that was not sent.

use crucible_kit::Look;
use crucible_theme::icons;
use rune::{El, el};
use rune_kit::{MenuEntry, context_menu};

use super::{Submenu, apart, harmful, item, more};
use crate::app::App;
use crate::settings::Page;

pub fn unsent_menu(app: &App, look: &Look) -> Vec<El> {
    let texts = look.texts;
    let mut layer = Vec::new();
    let Some((id, at)) = app.list.unsent_menu else { return layer };
    let Some(draft) = app.unsent.get(id) else { return layer };
    let project = draft.project.and_then(|it| app.state.projects.get(&it));
    let copies = |glyph, name, key, said: String| {
        MenuEntry::item(item(look, glyph, name, key).on_select_tx(move |app: &mut App, tx| {
            app.close_menu();
            tx.copy(said.clone());
        }))
    };
    let path = project.map(|it| copies(&icons::FOLDER, texts.path, "copy-path", it.root.clone()));
    let branch =
        draft.branch().map(|it| copies(&icons::GIT_BRANCH, texts.branch_below, "copy-branch", it.clone()));
    let ways: Vec<_> = path.into_iter().chain(branch).collect();
    let copy = item(look, &icons::COPY, texts.copy, "copy");
    let copy = if ways.is_empty() { copy.aria_disabled(true) } else { more(app, copy, Submenu::Copy, ways) };
    let settings = project.map(|it| it.id).map(|project| {
        item(look, &icons::SETTINGS, texts.project_settings, "project").on_select(move |app: &mut App| {
            app.close_menu();
            app.show_scope(Some(project));
            app.show_page(Page::Projects);
        })
    });
    let discard =
        harmful(look, &icons::TRASH, texts.discard_draft, "discard").on_select(move |app: &mut App| {
            app.close_menu();
            app.discard_unsent(id);
        });
    let menu = context_menu("unsent-menu", el(), Some(at)).label(texts.more).on_close(App::close_menu);
    let menu = [copy].into_iter().chain(settings).fold(menu, |menu, it| menu.item(it));
    menu.custom(apart(look)).item(discard).build_overlay(&look.theme.kit, &mut layer);
    layer
}
