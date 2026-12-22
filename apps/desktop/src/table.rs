//! The ways to copy a table of an answer.

use crucible_chat::{Copied, TableShown, copied};
use crucible_kit::Look;
use crucible_proto::Reason;
use rune::{El, Tx, col, el};
use rune_kit::{Menu, MenuItem, MenuState, Placement};

use crate::app::App;
use crate::reason::own;

/// The table whose ways to be copied are open.
#[derive(Default)]
pub struct Table {
    shown: Option<TableShown>,
    /// One that is painted as a picture right now, by its source.
    painted: Option<String>,
    menu: MenuState,
}

/// What is painted, and the room around it.
const PICTURE: &str = "table-picture";
const MARGIN: f32 = 16.0;
/// Each column has at least so much room.
const COLUMN: f32 = 160.0;
const HIGHEST: f32 = 20_000.0;

impl App {
    fn paint_table(&mut self, source: String, tx: &mut Tx) {
        self.table.painted = Some(source);
        tx.capture_subtree(PICTURE, |app: &mut App, painted, tx: &mut Tx| {
            app.table.painted = None;
            match painted {
                Ok(picture) => match app.pictures.of(&picture) {
                    Some(image) => tx.copy_image(&image),
                    None => app.problem = Some(Reason::NoImage.into()),
                },
                Err(error) => app.problem = Some(own(&error)),
            }
        });
    }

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
    let source = table.source.clone();
    let menu = menu.item(
        MenuItem::new(texts.copy_as_png)
            .key("png")
            .on_select_tx(move |app: &mut App, tx: &mut Tx| app.paint_table(source.clone(), tx)),
    );
    menu.build_overlay(&look.theme.kit, layer);
}

/// The whole table where nobody sees it, also what is out of sight in the conversation.
pub fn painted(app: &App, look: &Look) -> Option<El> {
    let source = app.table.painted.as_ref()?;
    let table = look.markdown(source).scroll_wide(false).build(&look.theme.kit);
    let columns = source.lines().next().map_or(0, |it| it.matches('|').count().saturating_sub(1));
    let wide = (columns as f32 * COLUMN).max(look.chat + 2.0 * MARGIN);
    let whole = col().key(PICTURE).w(wide).padding(MARGIN).fill(look.theme.t.background).child(table);
    Some(
        el().key("table-painting")
            .absolute(0.0, 0.0)
            .size(1.0, 1.0)
            .clip_x()
            .clip_y()
            .a11y_hidden()
            .child(col().key("room").size(wide, HIGHEST).items_start().child(whole)),
    )
}
