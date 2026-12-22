//! The ways to copy a table of an answer.

use crucible_chat::{Copied, TableShown, copied};
use crucible_kit::Look;
use rune::{El, Tx};
use rune_kit::{Menu, MenuItem, MenuState, Placement};

use crate::app::App;

/// The table whose ways to be copied are open.
#[derive(Default)]
pub struct Table {
    shown: Option<TableShown>,
    menu: MenuState,
}

impl App {
    pub fn offer_table(&mut self, table: TableShown) {
        self.table.shown = Some(table);
        self.table.menu.open();
    }
}

pub fn menu(app: &App, look: &Look, layer: &mut Vec<El>) {
    let Some(table) = &app.table.shown else { return };
    let texts = look.texts;
    let ways = [
        ("markdown", texts.copy_as_markdown, Copied::Markdown),
        ("csv", texts.copy_as_csv, Copied::Csv),
        ("html", texts.copy_as_html, Copied::Html),
        ("chat-apps", texts.copy_for_chat_apps, Copied::Chat),
    ];
    let menu = Menu::new(&table.menu)
        .label(texts.copy_table)
        .placement(Placement::BottomEnd)
        .open_state(&app.table.menu, |app: &mut App| &mut app.table.menu);
    let menu = ways.into_iter().fold(menu, |menu, (key, name, how)| {
        let source = table.source.clone();
        let item = MenuItem::new(name).key(key);
        menu.item(item.on_select_tx(move |_: &mut App, tx: &mut Tx| tx.copy_rich(copied(&source, how))))
    });
    menu.build_overlay(&look.theme.kit, layer);
}
