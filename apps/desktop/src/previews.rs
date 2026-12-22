//! What is in a file that is no text, as far as this computer can show it.

mod clip;
mod font;
pub mod page;
mod pdf;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crucible_kit::{Look, no_preview as unseen};
use rune::{El, Tx, Waker};

use self::clip::Clip;
use self::font::Font;
use self::pdf::Pdf;
use crate::app::App;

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
            Kind::Sound | Kind::Film => Self::Clip(Clip::open(path, kind == Kind::Sound, waker)),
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
    version: String,
    what: What,
}

#[derive(Default)]
pub struct Previews {
    waker: Option<Waker>,
    /// Filled while drawing, since only then is known what is needed.
    shown: RefCell<Option<Shown>>,
}

impl Previews {
    pub fn start(&mut self, waker: Waker) {
        self.waker = Some(waker);
    }

    fn clip(&mut self) -> Option<&mut Clip> {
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
    fn open(&self, path: PathBuf, version: &str, kind: Kind) {
        let mut shown = self.shown.borrow_mut();
        shown.take_if(|it| it.path != path || (it.version != version && !it.what.plays()));
        shown.get_or_insert_with(|| Shown {
            what: What::open(kind, &path, self.waker.as_ref()),
            path,
            version: version.to_owned(),
        });
    }
}

impl App {
    /// Whether what is shown has moved on. A file that is out of sight is let go, and falls silent.
    pub fn keep_previews(&mut self, tx: &mut Tx) -> bool {
        let sight = self.panel.open && self.panel.shown.is_files();
        let open = self.files.opened().filter(|_| sight).and_then(|it| self.full_path(it));
        let shown = self.previews.shown.get_mut();
        shown.take_if(|it| open.as_ref() != Some(&it.path));
        match shown.as_mut().map(|it| &mut it.what) {
            None => false,
            Some(What::Font(font)) => font.arrived(tx),
            Some(What::Pdf(pdf)) => pdf.arrived(),
            Some(What::Clip(clip)) => {
                if clip.plays() {
                    tx.wake_after(PACE);
                }
                clip.moved()
            }
        }
    }
}

/// A file as it looks or sounds, if it is of a kind that can be shown and lies on this computer.
pub fn preview(app: &App, look: &Look, path: &str, version: &str, room: f32) -> Option<El> {
    if page::is_page(path) {
        return Some(page::view(app, look, path, version, room));
    }
    let kind = Kind::of(path)?;
    if app.elsewhere().is_some() {
        return None;
    }
    app.previews.open(app.full_path(path)?, version, kind);
    let shown = app.previews.shown.borrow();
    Some(match &shown.as_ref()?.what {
        What::Clip(clip) => clip::view(clip, path, look, room),
        What::Font(font) => font::view(font, look),
        What::Pdf(pdf) => pdf::view(pdf, look, room),
    })
}
