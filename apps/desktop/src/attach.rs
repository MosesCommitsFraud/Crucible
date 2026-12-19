//! Files and images that go along with a message.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crucible_kit::{Look, file, icon_button, picture, working};
use crucible_proto::{Attachment, Failure, ThreadId};
use crucible_theme::{font, icons, size};
use rune::{ClipboardContent, El, FileDialogOptions, Image, ImageCache, Tx, Waker, row, text};

use crate::app::App;
use crate::link::Given;
use crate::picker::current;
use crate::reason::own;

/// How high an image is where the message is written.
const SMALL: f32 = 56.0;
/// The longest side that is kept in memory, in points and for sharp screens.
const KEPT: (f32, f32) = (340.0, 2.0);

/// The same for an image that is looked at by itself.
const LARGE: (f32, f32) = (1600.0, 2.0);

/// What belongs to a draft, besides its text.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Attached {
    pub files: Vec<Attachment>,
    /// How many images the daemon has not taken yet.
    pub pending: usize,
}

/// The images of the open thread.
#[derive(Default)]
pub struct Pictures {
    cache: Option<ImageCache>,
    /// Filled while drawing, since only then is known what is needed.
    shown: RefCell<HashMap<String, Image>>,
    /// The one in the file view, with its version.
    large: RefCell<Option<(PathBuf, String, Image)>>,
    /// How many of them had arrived when the window was last told.
    arrived: usize,
}

impl Pictures {
    pub fn start(&mut self, waker: Waker) {
        self.cache = Some(ImageCache::new(waker));
    }

    pub fn get(&self, path: &str) -> Option<Image> {
        let cache = self.cache.as_ref()?;
        let mut shown = self.shown.borrow_mut();
        let load = || cache.file_scaled(path, KEPT.0, KEPT.1);
        Some(shown.entry(path.to_owned()).or_insert_with(load).clone())
    }

    pub fn large(&self, path: &Path, version: &str) -> Option<Image> {
        let cache = self.cache.as_ref()?;
        let mut large = self.large.borrow_mut();
        // The cache only reads a file again once nobody has the old image any more.
        large.take_if(|it| it.0 != path || it.1 != version);
        let load = || (path.to_owned(), version.to_owned(), cache.file_scaled(path, LARGE.0, LARGE.1));
        Some(large.get_or_insert_with(load).2.clone())
    }

    /// Whether one has arrived since. Its size was not known before, so the window has to be laid out again.
    pub fn arrived(&mut self) -> bool {
        let shown = self.shown.get_mut().values();
        let large = self.large.get_mut().iter().map(|it| &it.2);
        let arrived = shown.chain(large).filter(|it| it.is_ready()).count();
        std::mem::replace(&mut self.arrived, arrived) != arrived
    }

    pub fn forget(&mut self) {
        self.shown.get_mut().clear();
        self.large.get_mut().take();
    }
}

/// Whether the daemon may take it as an image. Everything else is for the agent to read.
pub fn is_image(path: &Path) -> bool {
    let end = path.extension().and_then(|it| it.to_str()).map(str::to_lowercase);
    end.is_some_and(|it| ["png", "jpg", "jpeg", "gif", "webp"].contains(&it.as_str()))
}

/// A file as it is, by its place.
pub fn plain(path: &Path) -> Attachment {
    let shown = path.file_name().unwrap_or(path.as_os_str());
    Attachment {
        name: shown.to_string_lossy().into_owned(),
        path: path.to_string_lossy().into_owned(),
        image: false,
    }
}

impl App {
    pub fn attached(&self) -> &[Attachment] {
        self.attached.get(&self.open).map(|it| it.files.as_slice()).unwrap_or_default()
    }

    /// Whether something is still on its way to the daemon.
    pub fn attaching(&self) -> bool {
        self.attached.get(&self.open).is_some_and(|it| it.pending > 0)
    }

    pub fn attach_files(&mut self, files: &[PathBuf]) {
        for path in files {
            if is_image(path) {
                self.attach(Given::File(path.clone()));
            } else {
                self.add(self.open, plain(path));
            }
        }
    }

    fn attach(&mut self, given: Given) {
        if let Some(link) = &self.link {
            link.attach(self.open, given);
            self.attached.entry(self.open).or_default().pending += 1;
        }
    }

    /// The daemon has taken an image, or not.
    pub fn taken(&mut self, draft: Option<ThreadId>, result: Result<Attachment, Failure>) {
        let attached = self.attached.entry(draft).or_default();
        attached.pending = attached.pending.saturating_sub(1);
        match result {
            Ok(attachment) => self.add(draft, attachment),
            Err(problem) => self.problem = Some(problem),
        }
    }

    fn add(&mut self, draft: Option<ThreadId>, attachment: Attachment) {
        let files = &mut self.attached.entry(draft).or_default().files;
        if !files.iter().any(|it| it.path == attachment.path) {
            files.push(attachment);
        }
    }

    fn detach(&mut self, path: &str) {
        if let Some(attached) = self.attached.get_mut(&self.open) {
            attached.files.retain(|it| it.path != path);
        }
    }

    /// Says whether the clipboard held something to attach. Text is pasted as always.
    pub fn paste(&mut self, content: &ClipboardContent) -> bool {
        if !content.files().is_empty() {
            self.attach_files(content.files());
            return true;
        }
        // Text processors also offer a picture of the text.
        match content.image().filter(|_| content.text().is_empty()) {
            Some(image) => self.attach(Given::Pasted(image.png().to_vec())),
            None => return false,
        }
        true
    }

    pub fn pick_files(&mut self, tx: &mut Tx) {
        tx.open_files(FileDialogOptions::default(), |app: &mut App, chosen, _| match chosen {
            Ok(Some(files)) => app.attach_files(&files),
            Ok(None) => {}
            Err(error) => app.problem = Some(own(&error)),
        });
    }
}

/// One of them, as in a message.
pub fn shown(app: &App, look: &Look, it: &Attachment, height: f32) -> El {
    if it.image {
        picture(look, &it.name, app.pictures.get(&it.path).as_ref(), height)
    } else {
        file(look, &it.path)
    }
}

/// What the message being written has, each with a button to take it away.
pub fn attached(app: &App, look: &Look) -> Option<El> {
    let files = app.attached();
    if files.is_empty() && !app.attaching() {
        return None;
    }
    let entries = files.iter().enumerate().map(|(index, it)| {
        let path = it.path.clone();
        let label = format!("{}: {}", look.texts.remove, it.name);
        let remove = icon_button(look, &icons::X, &label)
            .key("remove")
            .size(22.0, 22.0)
            .on_press(move |app: &mut App| app.detach(&path));
        row()
            .key(index.to_string())
            .gap(2.0)
            .center_y()
            .child(shown(app, look, it, SMALL).key("shown"))
            .child(remove)
    });
    let pending = app.attaching().then(|| {
        row().key("pending").size(size::ROW, size::ROW).center().child(working(look, look.theme.muted))
    });
    Some(
        row()
            .key("attached")
            .w_full()
            .px(4.0)
            .pt(4.0)
            .gap(8.0)
            .flex_wrap()
            .children(entries)
            .children(pending),
    )
}

/// Says if the chosen model would not see the images.
pub fn blind(app: &App, look: &Look) -> Option<El> {
    let model = current(app).filter(|it| it.blind && app.attached().iter().any(|it| it.image))?;
    let note = format!("{} {}", model.name, look.texts.is_blind);
    Some(text(note).key("blind").font(font::SMALL).color(look.theme.attention).wrap().px(8.0))
}
