//! What can be done with an image, wherever it is shown.

use std::path::{MAIN_SEPARATOR_STR, Path};

use crucible_kit::{Look, split_path};
use crucible_proto::Attachment;
use crucible_theme::icons;
use rune::{El, FileDialogOptions, Icon, PointerPress, Tx, el};
use rune_kit::{MenuItem, context_menu};

use crate::app::App;
use crate::attach::can_show;
use crate::reason::own;

pub struct PictureMenu {
    path: String,
    at: PointerPress,
    /// It is shown as a file already.
    opened: bool,
}

impl App {
    pub fn offer_picture(&mut self, path: &str, at: PointerPress) {
        self.picture_menu = Some(PictureMenu { path: path.to_owned(), at, opened: false });
    }

    /// The image of the file view, or one that the open file names.
    pub fn offer_file_picture(&mut self, path: &str, at: PointerPress) {
        let opened = self.files.opened() == Some(path);
        if let Some(path) = self.full_path(path) {
            let path = path.to_string_lossy().into_owned();
            self.picture_menu = Some(PictureMenu { path, at, opened });
        }
    }

    /// The path of a file from the folder of the open thread, if it is in there.
    fn path_inside(&self, path: &str) -> Option<String> {
        let inside = Path::new(path).strip_prefix(&self.thread()?.workdir).ok()?;
        Some(inside.to_string_lossy().into_owned())
    }

    fn save_picture(&mut self, from: String, tx: &mut Tx) {
        let name = Some(split_path(&from).1.to_owned());
        let options = FileDialogOptions { file_name: name, ..FileDialogOptions::default() };
        tx.save_file(options, move |app: &mut App, chosen, _| {
            let done = match chosen {
                Ok(Some(to)) => std::fs::copy(from, to).map(drop).map_err(|error| own(&error)),
                Ok(None) => Ok(()),
                Err(error) => Err(own(&error)),
            };
            if let Err(problem) = done {
                app.problem = Some(problem);
            }
        });
    }
}

/// The image that an answer names, in the folder `root`, unless that is on another computer.
pub fn image_at(app: &App, root: &str, source: &str) -> Option<Attachment> {
    if app.elsewhere().is_some() {
        return None;
    }
    let path = crucible_kit::Place::read(source)?.path;
    let path = Path::new(root).join(path.replace('/', MAIN_SEPARATOR_STR));
    can_show(&path).then(|| Attachment { image: true, ..crate::attach::plain(&path) })
}

/// The kit leaves it to the entry to close the menu.
fn item(key: &str, glyph: &'static Icon, said: &str, does: impl Fn(&mut App, &mut Tx) + 'static) -> MenuItem {
    MenuItem::new(said).key(key).icon(glyph).on_select_tx(move |app: &mut App, tx: &mut Tx| {
        app.picture_menu = None;
        does(app, tx);
    })
}

pub fn overlay(app: &App, look: &Look, layer: &mut Vec<El>) {
    let Some(menu) = &app.picture_menu else { return };
    let texts = look.texts;
    let inside = app.path_inside(&menu.path);
    let shown = app.pictures.enlarged(&menu.path);
    let [copied, saved, outside] = [0; 3].map(|_| menu.path.clone());
    let mut items =
        vec![item("path", &icons::COPY, texts.copy_whole_path, move |_, tx| tx.copy(copied.clone()))];
    if let Some(inside) = inside {
        let named = inside.replace('\\', "/");
        let copies = move |_: &mut App, tx: &mut Tx| tx.copy(inside.clone());
        items.push(item("relative", &icons::COPY, texts.copy_relative_path, copies));
        if !menu.opened {
            items.push(item("view", &icons::FILE, texts.open_in_viewer, move |app, tx| {
                app.enlarged = None;
                app.open_file(&named, None, tx);
            }));
        }
    }
    items.extend([
        item("save", &icons::DOWNLOAD, texts.save_image, move |app, tx| app.save_picture(saved.clone(), tx)),
        item("copy", &icons::IMAGE, texts.copy_image, move |_, tx| {
            if let Some(image) = &shown {
                tx.copy_image(image);
            }
        }),
        item("open", &icons::EXTERNAL_LINK, texts.open_outside, move |_, tx| drop(tx.open_path(&outside))),
    ]);
    items
        .into_iter()
        .fold(context_menu("image-menu", el(), Some(menu.at)).label(texts.more), |menu, it| menu.item(it))
        .on_close(|app: &mut App| app.picture_menu = None)
        .build_overlay(&look.theme.kit, layer);
}
