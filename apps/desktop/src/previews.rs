//! What is in a file that is no text, as far as this computer can show it.

mod afar;
mod clip;
mod font;
mod full;
pub mod page;
mod pdf;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use crucible_files::is_outside;
use crucible_kit::{Link, Look, Place, no_preview as unseen, split_path};
use rune::{El, PointerPress, Tx, Waker};

use self::clip::{Clip, Whose};
use self::font::Font;
use self::full::Full;
pub use self::full::dialog as full_dialog;
use self::pdf::Pdf;
use crate::afar::{Here, OPENED, PLAYED};
use crate::app::App;
use crate::attach::is_image;
use crate::picture_menu::named_file;

/// How often a rail is moved on while something plays.
const PACE: Duration = Duration::from_millis(66);

/// What the end of a name says about a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Sound,
    Film,
    Font,
    Pdf,
}

impl Kind {
    fn of(path: &str) -> Option<Self> {
        let end = Path::new(path).extension()?.to_str()?.to_ascii_lowercase();
        Some(match end.as_str() {
            "mp3" | "wav" | "ogg" | "oga" | "flac" | "aac" | "m4a" | "opus" | "aif" | "aiff" | "weba" => {
                Self::Sound
            }
            "avi" | "m4v" | "mkv" | "mov" | "mp4" | "ogv" | "webm" => Self::Film,
            "ttf" | "otf" | "woff" | "woff2" => Self::Font,
            "pdf" if pdf::DRAWS => Self::Pdf,
            _ => return None,
        })
    }
}

enum What {
    Clip(Clip),
    Font(Font),
    Pdf(Box<Pdf>),
}

impl What {
    fn open(kind: Kind, path: &Path, waker: Option<&Waker>) -> Self {
        match kind {
            Kind::Sound | Kind::Film => Self::Clip(Clip::open(Whose::File, path, kind == Kind::Sound, waker)),
            Kind::Font => Self::Font(Font::open(path, waker)),
            Kind::Pdf => Self::Pdf(Box::new(Pdf::open(path, waker))),
        }
    }

    fn plays(&self) -> bool {
        matches!(self, Self::Clip(clip) if clip.plays())
    }
}

/// The open file, once something of it was drawn.
struct Shown {
    path: PathBuf,
    /// Where it is read. That is another place if it was brought here from another computer.
    file: PathBuf,
    version: String,
    what: What,
}

#[derive(Default)]
pub struct Previews {
    waker: Option<Waker>,
    /// Filled while drawing, since only then is known what is needed.
    shown: RefCell<Option<Shown>>,
    /// Those of the conversation by their paths, and whether each was drawn last time.
    talk: RefCell<HashMap<Rc<str>, (Clip, bool)>>,
    /// The film over the whole window.
    large: Option<String>,
    /// The film over the whole screen.
    full: Option<Full>,
    /// Whether the window fills the screen.
    fills: Cell<bool>,
}

impl Previews {
    pub fn start(&mut self, waker: Waker) {
        self.waker = Some(waker);
    }

    /// Before everything is drawn: what was out of sight the last time falls silent and is let go.
    pub fn begin(&self, fills: bool) {
        self.fills.set(fills);
        self.talk.borrow_mut().retain(|_, it| std::mem::take(&mut it.1));
    }

    /// Nothing of the thread that was open is held any more.
    pub fn forget(&mut self) {
        self.shown.get_mut().take();
        self.talk.get_mut().clear();
    }

    /// The clip is read from `file`, and is known by its path.
    fn in_talk<T>(&self, path: &str, file: &Path, kind: Kind, draw: impl FnOnce(&Clip) -> T) -> T {
        let mut talk = self.talk.borrow_mut();
        if !talk.contains_key(path) {
            let name: Rc<str> = path.into();
            let sound = kind == Kind::Sound;
            let clip = Clip::open(Whose::Talk(name.clone()), file, sound, self.waker.as_ref());
            talk.insert(name, (clip, true));
        }
        let it = talk.get_mut(path).expect("it was just put there");
        it.1 = true;
        draw(&it.0)
    }

    /// Whether something plays in the conversation.
    #[cfg(test)]
    pub fn sounds(&self) -> bool {
        self.talk.borrow().values().any(|it| it.0.plays())
    }

    #[cfg(test)]
    pub fn kept(&self) -> usize {
        self.talk.borrow().len()
    }

    /// Opens a film and waits until its size is known, for a still.
    #[cfg(debug_assertions)]
    pub fn wait_for(&self, path: &Path) {
        let known = || self.in_talk(&path.to_string_lossy(), path, Kind::Film, Clip::is_known);
        for _ in 0..200 {
            if known() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn clip(&mut self, whose: &Whose) -> Option<&mut Clip> {
        if let Whose::Talk(path) = whose {
            return self.talk.get_mut().get_mut(path).map(|it| &mut it.0);
        }
        match &mut self.shown.get_mut().as_mut()?.what {
            What::Clip(clip) => Some(clip),
            _ => None,
        }
    }

    fn pdf(&mut self) -> Option<&mut Pdf> {
        match &mut self.shown.get_mut().as_mut()?.what {
            What::Pdf(pdf) => Some(pdf),
            _ => None,
        }
    }

    /// Opens the file, unless it is the one that is open. What plays goes on although the file has changed.
    fn open(&self, path: PathBuf, file: PathBuf, version: &str, kind: Kind) {
        let mut shown = self.shown.borrow_mut();
        let changed = |it: &Shown| it.version != version || it.file != file;
        shown.take_if(|it| it.path != path || (changed(it) && !it.what.plays()));
        shown.get_or_insert_with(|| Shown {
            what: What::open(kind, &file, self.waker.as_ref()),
            path,
            file,
            version: version.to_owned(),
        });
    }
}

impl App {
    /// Whether what is shown has moved on. A file that is out of sight is let go, and falls silent.
    pub fn keep_previews(&mut self, tx: &mut Tx) -> bool {
        let sight = self.panel.open && self.panel.shown.is_files();
        let open = self.files.opened().filter(|_| sight).and_then(|it| self.full_path(it));
        let film = self.enlarged.as_ref().map(|it| it.image().path.clone()).filter(|it| is_film(it));
        let previews = &mut self.previews;
        previews.shown.get_mut().take_if(|it| open.as_ref() != Some(&it.path));
        let talk = previews.talk.get_mut();
        if previews.large != film {
            let stops = previews.large.take().and_then(|it| talk.get(it.as_str()));
            stops.iter().for_each(|it| it.0.pause());
            // It is only there once it was drawn.
            match film.as_ref().map(|it| talk.get(it.as_str())) {
                Some(Some(it)) => {
                    it.0.play();
                    previews.large = film;
                }
                Some(None) => tx.wake_after(PACE),
                None => {}
            }
        }
        self.keep_full(tx);
        let previews = &mut self.previews;
        let talk = previews.talk.get_mut();
        let mut moved = false;
        let mut plays = false;
        let mut follow = |clip: &mut Clip| {
            plays |= clip.plays();
            moved |= clip.moved();
        };
        talk.values_mut().for_each(|it| follow(&mut it.0));
        let other = match previews.shown.get_mut().as_mut().map(|it| &mut it.what) {
            None => false,
            Some(What::Font(font)) => font.arrived(tx),
            Some(What::Pdf(pdf)) => pdf.arrived(),
            Some(What::Clip(clip)) => {
                follow(clip);
                false
            }
        };
        if plays {
            tx.wake_after(PACE);
        }
        other | moved
    }
}

pub fn is_film(path: &str) -> bool {
    Kind::of(path) == Some(Kind::Film)
}

/// A film or a sound that an answer in the folder `root` names, or that the user sent, to be played where it is.
pub fn in_talk(app: &App, look: &Look, root: &str, source: &str) -> Option<El> {
    let kind = Kind::of(source).filter(|it| matches!(it, Kind::Film | Kind::Sound))?;
    let path = named_file(app, root, source)?;
    let path = path.to_string_lossy();
    let name = split_path(&path).1;
    let clip = match app.here(&path, None, PLAYED)? {
        Here::At(file) => app.previews.in_talk(&path, &file, kind, |clip| clip::in_talk(clip, name, look)),
        Here::Coming(..) => afar::coming(look, name),
        // It is named like any other file, and can be opened.
        Here::Large | Here::Failed(_) => return None,
    };
    Some(offering(clip, &path))
}

/// The first picture of a film the user sent, in this size. A press shows it large.
pub fn tile(app: &App, look: &Look, path: &str, size: [f32; 2]) -> Option<El> {
    if !is_film(path) {
        return None;
    }
    let file = app.file_here(path, None, PLAYED)?;
    let name = split_path(path).1;
    let tile = app.previews.in_talk(path, &file, Kind::Film, |clip| clip::tile(clip, name, look, size));
    let film = crate::attach::plain(Path::new(path));
    Some(offering(tile, path).on_press(move |app: &mut App| app.enlarge(film.clone())))
}

/// A film over the whole window, as soon as it is here.
pub fn large(app: &App, look: &Look, path: &str, most: [f32; 2]) -> Option<El> {
    let name = split_path(path).1;
    let file = app.file_here(path, None, OPENED)?;
    Some(app.previews.in_talk(path, &file, Kind::Film, |clip| clip::large(clip, name, look, most)))
}

/// The menu of its file.
fn offering(it: El, path: &str) -> El {
    let place = Place { path: path.to_owned(), line: None };
    it.on_secondary_press(move |app: &mut App, at: PointerPress, _: &mut Tx| {
        app.offer_link(Link::File(place.clone()), at);
    })
}

/// A file as it looks or sounds, if it is of a kind that can be shown. While one is brought here from another
/// computer, this says how far it is.
pub fn preview(app: &App, look: &Look, path: &str, version: &str, room: f32) -> Option<El> {
    if page::is_page(path) && !is_outside(path) {
        return Some(page::view(app, look, path, version, room));
    }
    let kind = Kind::of(path);
    if kind.is_none() && !is_image(Path::new(path)) {
        return None;
    }
    let whole = app.full_path(path)?;
    let file = match app.here(&whole.to_string_lossy(), Some(version), OPENED)? {
        Here::At(file) => file,
        there => return Some(afar::view(look, &there)),
    };
    // An image has a view of its own.
    app.previews.open(whole, file, version, kind?);
    let shown = app.previews.shown.borrow();
    Some(match &shown.as_ref()?.what {
        What::Clip(clip) => clip::view(clip, path, look, room),
        What::Font(font) => font::view(font, look),
        What::Pdf(pdf) => pdf::view(app, pdf, path, look, room),
    })
}
