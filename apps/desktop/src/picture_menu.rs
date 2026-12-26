//! What can be done with an image, wherever it is shown.

use std::path::{Path, PathBuf};

use crucible_kit::{Look, split_path};
use crucible_proto::{Attachment, Reason};
use crucible_theme::icons;
use rune::{El, FileDialogOptions, Icon, Image, PointerPress, Tx, el};
use rune_kit::{MenuItem, context_menu};

use crate::afar::{OPENED, joined};
use crate::app::App;
use crate::attach::can_show;
use crate::outside::placed;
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

    /// An image in full size, by its whole path.
    pub fn enlarged_picture(&self, path: &str) -> Option<Image> {
        self.pictures.enlarged(&self.file_here(path, None, OPENED)?.to_string_lossy())
    }

    /// The path of a file from the folder of the open thread, if it is in there.
    fn path_inside(&self, path: &str) -> Option<String> {
        if self.elsewhere().is_some() {
            return self.whose_file(path).filter(|it| Some(it.0) == self.open).map(|it| it.1);
        }
        let inside = Path::new(path).strip_prefix(&self.thread()?.workdir).ok()?;
        Some(inside.to_string_lossy().into_owned())
    }

    fn save_picture(&mut self, from: String, tx: &mut Tx) {
        let there = self.elsewhere().map(|_| self.whose_file(&from));
        let name = Some(split_path(&from).1.to_owned());
        let options = FileDialogOptions { file_name: name, ..FileDialogOptions::default() };
        tx.save_file(options, move |app: &mut App, chosen, _| {
            let done = match (chosen, there) {
                (Ok(Some(to)), Some(Some((thread, inside)))) => return app.bring_copy(thread, inside, to),
                (Ok(Some(_)), Some(None)) => Err(Reason::OutsideProject.into()),
                (Ok(Some(to)), None) => copy(Path::new(&from), &to).map_err(|error| own(&error)),
                (Ok(None), _) => Ok(()),
                (Err(error), _) => Err(own(&error)),
            };
            if let Err(problem) = done {
                app.problem = Some(problem);
            }
        });
    }
}

/// Leaves a file alone that is to take the place of itself. On some systems it would be emptied before it is read.
pub fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
    let same = from.canonicalize().is_ok_and(|from| to.canonicalize().is_ok_and(|to| from == to));
    if same { Ok(()) } else { std::fs::copy(from, to).map(drop) }
}

/// The whole path of a file that an answer names, in the folder `root` of the thread. On another computer only
/// one that lies in there.
pub fn named_file(app: &App, root: &str, source: &str) -> Option<PathBuf> {
    let path = crucible_kit::Place::read(source)?.path;
    if app.elsewhere().is_none() {
        return Some(whole(root, std::env::home_dir().as_deref(), &path).into());
    }
    let path = whole(root, None, &path);
    app.whose_file(&path).map(|_| path.into())
}

/// Agents write whole paths in several ways, such as `/C:/a.png` or `/c/a.png`, and mean the same as in a link.
fn whole(root: &str, home: Option<&Path>, path: &str) -> String {
    joined(root, &placed(root, home, path))
}

/// The image that an answer names, in the folder `root`.
pub fn image_at(app: &App, root: &str, source: &str) -> Option<Attachment> {
    let path = named_file(app, root, source)?;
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
    let here = app.elsewhere().is_none();
    let shown = app.enlarged_picture(&menu.path);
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
    ]);
    if here {
        let opens = move |_: &mut App, tx: &mut Tx| drop(tx.open_path(&outside));
        items.push(item("open", &icons::EXTERNAL_LINK, texts.open_outside, opens));
    }
    items
        .into_iter()
        .fold(context_menu("image-menu", el(), Some(menu.at)).label(texts.more), |menu, it| menu.item(it))
        .on_close(|app: &mut App| app.picture_menu = None)
        .build_overlay(&look.theme.kit, layer);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_found_however_its_path_is_written() {
        let of = |path| whole("C:\\code\\app", Some(Path::new("C:\\Users\\me")), path);
        for path in
            ["C:/shots/a.png", "/C:/shots/a.png", "/c/shots/a.png", "C:\\shots\\a.png", "../../shots/a.png"]
        {
            assert_eq!(of(path), "C:\\shots\\a.png", "{path}");
        }
        assert_eq!(of("./out/a.png"), "C:\\code\\app\\out\\a.png");
        assert_eq!(of("~/a.png"), "C:\\Users\\me\\a.png");
        assert_eq!(whole("/code/app", None, "/shots/a.png"), "/shots/a.png");
        assert_eq!(whole("/code/app", None, "out/a.png"), "/code/app/out/a.png");
    }

    #[test]
    fn a_file_that_is_saved_over_itself_stays() {
        let folder = tempfile::tempdir().unwrap();
        let (one, two) = (folder.path().join("one"), folder.path().join("two"));
        std::fs::write(&one, "words").unwrap();
        copy(&one, &one).unwrap();
        copy(&one, &folder.path().join(".").join("one")).unwrap();
        copy(&one, &two).unwrap();
        assert_eq!([&one, &two].map(|it| std::fs::read_to_string(it).unwrap()), ["words", "words"]);
    }
}
