//! What can be done with a file or an address that a message mentions.

use std::path::{MAIN_SEPARATOR_STR, Path, PathBuf};

use crucible_kit::{Link, Look, Place};
use crucible_theme::icons;
use rune::{El, Icon, PointerPress, Tx, el};
use rune_kit::{MenuItem, context_menu};

use crate::afar::joined;
use crate::app::App;
use crate::attach::{can_show, plain};
use crate::browser::file_address;

pub struct LinkMenu {
    link: Link,
    at: PointerPress,
    /// The folder that short paths begin in.
    root: PathBuf,
}

impl App {
    pub fn offer_link(&mut self, link: Link, at: PointerPress) {
        let link = match link {
            Link::File(Place { path, line }) => Link::File(Place { path: self.inside(&path), line }),
            Link::Number(said) => match self.number_address(&said) {
                Some(address) => Link::Web(address),
                None => return,
            },
            link => link,
        };
        let root = self.thread().map(|it| it.workdir.clone()).unwrap_or_default();
        self.offer_link_in(&root, link, at);
    }

    pub fn offer_link_in(&mut self, root: &str, link: Link, at: PointerPress) {
        if !matches!(link, Link::Thread(_) | Link::Number(_)) {
            self.link_menu = Some(LinkMenu { link, at, root: root.into() });
        }
    }
}

/// The kit leaves it to the entry to close the menu.
fn item(key: &str, glyph: &'static Icon, said: &str, does: impl Fn(&mut App, &mut Tx) + 'static) -> MenuItem {
    MenuItem::new(said).key(key).icon(glyph).on_select_tx(move |app: &mut App, tx: &mut Tx| {
        app.link_menu = None;
        does(app, tx);
    })
}

/// Links the open thread to the pull request or the issue behind an address, or takes the link away.
fn linking(app: &App, address: &str, look: &Look) -> Option<MenuItem> {
    let (thread, key) = (app.open?, app.link_at(address)?);
    if app.is_linked(thread, key) {
        return Some(item("unlink", &icons::UNLINK_2, look.texts.unlink_from_this, move |app, _| {
            app.unlink_thread(thread, key);
        }));
    }
    let link =
        item("link", &icons::LINK, look.texts.link_to_this, move |app, _| app.link_unseen(thread, key));
    app.can_link(thread, key.project).then_some(link)
}

fn of_address(app: &App, address: &str, look: &Look) -> Vec<MenuItem> {
    let texts = look.texts;
    let [beside, outside, copied] = [0; 3].map(|_| address.to_owned());
    let own = [
        item("beside", &icons::WORLD, texts.open_in_own_browser, move |app, tx| {
            app.open_in_browser(beside.clone(), tx);
        }),
        item("outside", &icons::EXTERNAL_LINK, texts.browser_outside, move |_, tx| {
            drop(tx.open_url(&outside));
        }),
        item("copy", &icons::COPY, texts.copy_link, move |_, tx| tx.copy(copied.clone())),
    ];
    linking(app, address, look).into_iter().chain(own).collect()
}

fn of_file(app: &App, root: &Path, place: &Place, look: &Look) -> Vec<MenuItem> {
    let texts = look.texts;
    let here = app.elsewhere().is_none();
    // On another computer the signs between folders may be others.
    let whole = if here {
        root.join(place.path.replace('/', MAIN_SEPARATOR_STR))
    } else {
        joined(&root.to_string_lossy(), &place.path).into()
    };
    let name = whole.to_string_lossy().into_owned();
    let line = place.line.map(|it| format!(":{it}")).unwrap_or_default();
    let mut items = Vec::new();
    if can_show(&whole) && (here || app.whose_file(&name).is_some()) {
        let image = crucible_proto::Attachment { image: true, ..plain(&whole) };
        items.push(item("preview", &icons::IMAGE, texts.preview_media, move |app, _| {
            app.enlarge(image.clone());
        }));
    }
    if here {
        let opened = name.clone();
        items.push(item("editor", &icons::EXTERNAL_LINK, texts.open_in_editor, move |app, tx| {
            app.open_in_usual(&opened, tx);
        }));
    }
    if is_page(&whole) {
        let address = file_address(&name);
        items.push(item("beside", &icons::WORLD, texts.open_in_own_browser, move |app, tx| {
            app.open_in_browser(address.clone(), tx);
        }));
    }
    if here {
        let shown = whole.clone();
        items.push(item("folder", &icons::FOLDER_OPEN, texts.show_in_folder, move |_, tx| {
            let _ = tx.reveal_path(&shown);
        }));
    }
    if let Ok(short) = whole.strip_prefix(root) {
        let short = format!("{}{line}", short.display());
        items.push(item("relative", &icons::COPY, texts.copy_relative_path, move |_, tx| {
            tx.copy(short.clone());
        }));
    }
    let name = name + &line;
    items.push(item("path", &icons::COPY, texts.copy_whole_path, move |_, tx| tx.copy(name.clone())));
    items
}

/// Whether a browser shows it as more than text.
fn is_page(path: &Path) -> bool {
    let ending = path.extension().map(|it| it.to_string_lossy().to_lowercase());
    ending.is_some_and(|it| matches!(&*it, "html" | "htm" | "pdf"))
}

pub fn overlay(app: &App, look: &Look, layer: &mut Vec<El>) {
    let Some(menu) = &app.link_menu else { return };
    let items = match &menu.link {
        Link::Web(address) => of_address(app, address, look),
        Link::File(place) => of_file(app, &menu.root, place, look),
        Link::Thread(_) | Link::Number(_) => return,
    };
    items
        .into_iter()
        .fold(context_menu("link-menu", el(), Some(menu.at)).label(look.texts.more), |menu, it| menu.item(it))
        .on_close(|app: &mut App| app.link_menu = None)
        .build_overlay(&look.theme.kit, layer);
}
