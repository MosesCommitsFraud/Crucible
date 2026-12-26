//! The tree and the open file, next to each other.

use std::sync::Arc;

use crucible_kit::{Link, Look, explorer, left_for_files};
use crucible_theme::font;
use rune::{El, Image, PointerPress, Tx, col, row, text};

use crate::{Browser, Change, bar, browse, is_outside, manage, page};

/// The field that looks for a file.
pub(crate) const NAMES: &str = "find-a-file";
/// How much of the room the tree takes at most, unless the user made it wider.
const SHARE: f32 = 0.5;

/// The other programs that can open a file.
pub struct Programs<'a> {
    pub names: Vec<&'a str>,
    /// The one the user took last, or else the usual one of the system.
    pub usual: Option<usize>,
    /// The sign of one of them, or of the usual one, this large.
    pub sign: &'a dyn Fn(Option<usize>, f32) -> El,
}

/// How the view finds its state within the window's, and what it cannot do by itself.
pub struct Access<S> {
    pub read: fn(&S) -> &Browser,
    pub write: fn(&mut S) -> &mut Browser,
    /// Opens a file, at this line counted from 1.
    pub open: fn(&mut S, &str, Option<usize>, &mut Tx),
    /// Shows what is in a folder of the project, with [`Browser::go_to_folder`].
    pub folder: fn(&mut S, &str, &mut Tx),
    /// Asks for what [`Browser::wanted`] returns.
    pub search: fn(&mut S),
    /// What the folder of all files is called.
    pub project: fn(&S) -> String,
    /// Reads the tree and the open file again. `None` where they stay as they are.
    pub refresh: Option<fn(&mut S)>,
    /// Asks where to keep a copy of the open file.
    pub keep_copy: Option<fn(&mut S, &str, &mut Tx)>,
    /// Opens a file with the program at this place, or with the usual one.
    pub open_with: fn(&mut S, &str, Option<usize>, &mut Tx),
    /// Shows a file in its folder.
    pub reveal: fn(&mut S, &str, &mut Tx),
    /// The full path of a file.
    pub full_path: fn(&S, &str) -> String,
    /// The folder of all files, where it is known.
    pub root: fn(&S) -> Option<String>,
    /// How a message mentions a file.
    pub mention: fn(&str) -> String,
    /// Mentions a file in the message that is being written.
    pub add_to_chat: fn(&mut S, &str, &mut Tx),
    pub change: fn(&mut S, Change),
    /// Puts a file or folder into the trash of the system.
    pub trash: fn(&mut S, &str, &mut Tx),
    /// The file as an image, if it is one. With another version it has to be loaded again.
    pub picture: fn(&S, &str, &str) -> Option<Image>,
    /// An image that a file names, by its path.
    pub pictured: fn(&S, &str) -> Option<Image>,
    /// Opens the menu for an image, by its path.
    pub offer_picture: Option<fn(&mut S, &str, PointerPress)>,
    /// The image that these bytes are, which are always the same for a name.
    pub inline: fn(&S, &str, &Arc<[u8]>) -> Option<Image>,
    /// Shows an image in the whole window.
    pub enlarge: fn(&mut S, &str),
    /// What is in a file that is no text and no image, or a page of HTML, `room` wide, where the app can show it.
    pub preview: fn(&S, &Look, &str, &str, f32) -> Option<El>,
    /// Shows a file in the app's own browser.
    pub browse: Option<fn(&mut S, &str, &mut Tx)>,
    /// Goes where a link leads that leaves the files.
    pub follow: fn(&mut S, Link, &mut Tx),
    /// Opens the menu for a link.
    pub offer_link: fn(&mut S, Link, PointerPress),
    /// Shows a diagram in the whole window.
    pub enlarge_diagram: fn(&mut S, String),
    /// Says in the language of the app why a file cannot be read.
    pub said: fn(&crucible_proto::Failure, &'static crucible_kit::Texts) -> String,
    /// Whether the files may be changed. Without, they can only be read, and only their names are searched.
    pub writable: bool,
}

impl<S> Clone for Access<S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S> Copy for Access<S> {}

/// `programs` can open a file too, unless it is on another computer.
pub fn browser<S: 'static>(
    state: &S,
    look: &Look,
    access: Access<S>,
    room: f32,
    programs: Option<&Programs<'_>>,
    layer: &mut Vec<El>,
) -> El {
    let browser = (access.read)(state);
    if access.writable {
        manage::menu(state, look, access, programs, layer);
    }
    let bar = browser.place().map(|_| bar::bar(state, look, access, programs, layer));
    let shown = match browser.open.as_deref() {
        None => browse::pane(state, look, access),
        Some(path) => {
            let alone = browser.habits.alone || is_outside(path);
            let left = if alone { room } else { left_for_files(room, browser.habits.wide, SHARE) };
            let page = page::page(state, path, left, look, access, programs);
            if alone {
                page
            } else {
                let tree = browse::pane(state, look, access);
                let wide = (browser.habits.wide, SHARE);
                explorer(look, room, wide, page, tree, move |state: &mut S, wide| {
                    (access.write)(state).habits.wide = wide;
                })
            }
        }
    };
    let shown = col().key("shown").w_full().grow(1.0).min_h(0.0).child(shown);
    col().key("files").w_full().grow(1.0).min_h(0.0).children(bar).child(shown)
}

/// Says below a list that it is not complete.
pub(crate) fn more(look: &Look, words: &str) -> El {
    row()
        .key("more")
        .w_full()
        .px(12.0)
        .py(8.0)
        .child(text(words.to_owned()).font(font::SMALL).color(look.theme.muted).wrap())
}
