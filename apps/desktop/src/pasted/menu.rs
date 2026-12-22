//! What can go along with a message: files, a folder of this computer, or a key.

use crucible_kit::{Button, Kind, Look, Size};
use crucible_theme::icons;
use rune::{El, FileDialogOptions, Tx};
use rune_kit::{Menu, MenuItem, Placement};

use crate::app::App;
use crate::field::chips;

impl App {
    /// The agent looks into it by itself, so its path is all it gets.
    fn pick_mentioned_folder(&mut self, tx: &mut Tx) {
        tx.open_folder(FileDialogOptions::default(), |app: &mut App, chosen, tx| match chosen {
            Ok(Some(folder)) => {
                let path = folder.to_string_lossy().replace('\\', "/");
                let written = chips::file(&format!("{}/", path.trim_end_matches('/')));
                let put = |edit: &mut rune::TextEdit| {
                    let at = edit.range().1;
                    chips::put(edit, at..at, &written);
                    edit.insert(" ");
                };
                app.put_apart(app.open, put);
                app.write(tx);
            }
            Ok(None) => {}
            Err(error) => app.problem = Some(crate::reason::own(&error)),
        });
    }
}

pub fn attach(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let (here, keys) = (app.elsewhere().is_none(), app.can_add_key());
    // An answer to a question is plain words.
    if app.question().is_some() || !(here || keys) {
        let files = Button::sign(&icons::PAPERCLIP, texts.attach).kind(Kind::GhostMuted).size(Size::Sm);
        let files = files.help(texts.attach);
        return files.build(look, |app: &mut App, tx: &mut Tx| app.pick_files(tx)).key("attach");
    }
    let says = match (here, keys) {
        (true, true) => texts.attach_any,
        (true, false) => texts.attach_folder,
        _ => texts.attach_secret,
    };
    let open = app.pasted.attaching.is_open();
    let trigger = Button::sign(&icons::PAPERCLIP, says).kind(Kind::GhostMuted).size(Size::Sm).help(says);
    let item = |name: &str, key: &'static str, glyph| MenuItem::new(name.to_owned()).key(key).icon(glyph);
    let files = item(texts.pick_files, "files", &icons::FILE);
    let mut menu = Menu::new("attach-what")
        .label(says)
        .trigger(trigger.on(open).face(look).key("attach"))
        .placement(Placement::TopStart)
        .open_state(&app.pasted.attaching, |app: &mut App| &mut app.pasted.attaching)
        .item(files.on_select_tx(|app: &mut App, tx: &mut Tx| {
            app.pick_files(tx);
            app.write(tx);
        }));
    if here {
        let folder = item(texts.pick_folder, "folder", &icons::FOLDER);
        menu = menu.item(folder.on_select_tx(|app: &mut App, tx: &mut Tx| app.pick_mentioned_folder(tx)));
    }
    if keys {
        let key = item(texts.pick_secret, "secret", &icons::KEY_ROUND);
        menu = menu.item(key.on_select_tx(|app: &mut App, tx: &mut Tx| app.add_key(tx)));
    }
    menu.build(&look.theme.kit, layer)
}
