//! Files and images that go along with a message.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crucible_kit::{Button, Look, Size, button, file, file_sign, icon_button, picture, working};
use crucible_proto::{Attachment, Failure, Reason, ThreadId};
use crucible_theme::{font, icons, size};
use rune::{
    ClipboardContent, Color, Cursor, El, FileDialogOptions, Image, ImageCache, SurfaceFit, Tx, Waker, col,
    icon, row, spacer, text,
};
use rune_kit::Dialog;

use crate::app::App;
use crate::link::Given;
use crate::others::Thing;
use crate::picker::current;
use crate::reason::own;

/// The longest side that is kept in memory, in points and for sharp screens.
const KEPT: (f32, f32) = (340.0, 2.0);

/// The same for an image that is looked at by itself.
const LARGE: (f32, f32) = (1600.0, 2.0);

/// So many parts of pages are kept as images.
const MOST_PARTS: usize = 24;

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
    /// The one in full size.
    enlarged: RefCell<Option<(String, Image)>>,
    /// One that is not a file here, by what it is known as.
    held: RefCell<Option<(String, Image)>>,
    /// Parts of the pages in the conversation, by the drawing they are of.
    parts: RefCell<HashMap<String, Image>>,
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

    /// An image from its bytes, kept while `key` stays the same.
    pub fn held(&self, key: &str, bytes: &std::sync::Arc<[u8]>) -> Option<Image> {
        let cache = self.cache.as_ref()?;
        let mut held = self.held.borrow_mut();
        held.take_if(|it| it.0 != key);
        let load = || (key.to_owned(), cache.load_scaled(bytes.clone(), LARGE.0, LARGE.1));
        Some(held.get_or_insert_with(load).1.clone())
    }

    /// Part of a page, from its bytes.
    pub fn part(&self, key: &str, bytes: &std::sync::Arc<[u8]>) -> Option<Image> {
        let cache = self.cache.as_ref()?;
        let mut parts = self.parts.borrow_mut();
        // Each takes much memory. Those in sight come back at once.
        if parts.len() >= MOST_PARTS && !parts.contains_key(key) {
            parts.clear();
        }
        let load = || cache.load_scaled(bytes.clone(), LARGE.0, LARGE.1);
        Some(parts.entry(key.to_owned()).or_insert_with(load).clone())
    }

    pub fn enlarged(&self, path: &str) -> Option<Image> {
        let cache = self.cache.as_ref()?;
        let mut enlarged = self.enlarged.borrow_mut();
        enlarged.take_if(|it| it.0 != path);
        let load = || (path.to_owned(), cache.file_scaled(path, LARGE.0, LARGE.1));
        Some(enlarged.get_or_insert_with(load).1.clone())
    }

    /// Whether one has arrived since. Its size was not known before, so the window has to be laid out again.
    pub fn arrived(&mut self) -> bool {
        let shown = self.shown.get_mut().values();
        let large = self.large.get_mut().iter().map(|it| &it.2);
        let enlarged = self.enlarged.get_mut().iter().map(|it| &it.1);
        let held = self.held.get_mut().iter().map(|it| &it.1);
        let parts = self.parts.get_mut().values();
        let arrived =
            shown.chain(parts).chain(large).chain(enlarged).chain(held).filter(|it| it.is_ready()).count();
        std::mem::replace(&mut self.arrived, arrived) != arrived
    }

    pub fn forget(&mut self) {
        self.shown.get_mut().clear();
        self.large.get_mut().take();
        self.enlarged.get_mut().take();
        self.parts.get_mut().clear();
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
            if self.elsewhere().is_some() && !is_image(path) {
                self.problem = Some(Reason::OtherMachine.into());
            } else if is_image(path) {
                self.attach(Given::File(path.clone()));
            } else {
                self.add(self.open, plain(path));
            }
        }
    }

    fn attach(&mut self, given: Given) {
        if let Some(link) = &self.link {
            let whole = !self.settings.fits_images;
            link.attach(self.open, given, self.project().map(Thing::Project), whole);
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

    pub fn add(&mut self, draft: Option<ThreadId>, attachment: Attachment) {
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
            None => return self.paste_text(content.text()),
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

/// A press shows it in full size.
fn opened(shown: El, it: &Attachment) -> El {
    let image = it.clone();
    shown
        .cursor(Cursor::Pointer)
        .role("button")
        .focusable(true)
        .on_press(move |app: &mut App| app.enlarged = Some(image.clone()))
}

/// One of them, as in a message.
pub fn shown(app: &App, look: &Look, it: &Attachment, height: f32) -> El {
    if it.image && app.elsewhere().is_none() {
        picture(look, &it.name, app.pictures.get(&it.path).as_ref(), height)
    } else {
        file(look, &it.path)
    }
}

/// How much of the window stays visible around an image in full size.
const AROUND: (f32, f32) = (96.0, 200.0);

pub fn dialog(app: &App, look: &Look, (width, height): (f32, f32), layer: &mut Vec<El>) {
    let Some(it) = &app.enlarged else { return };
    let space = [width - AROUND.0, height - AROUND.1].map(|it| it.max(120.0));
    let image = app.pictures.enlarged(&it.path);
    let shown = match image.as_ref().filter(|it| it.error().is_none()) {
        Some(image) => crucible_kit::full(look, &it.name, image, space),
        None => file(look, &it.name),
    };
    let wide = image.and_then(|it| it.intrinsic_size()).map_or(320.0, |it| it[0]).clamp(320.0, space[0]);
    let path = it.path.clone();
    let close = |app: &mut App| app.enlarged = None;
    let outside = icon_button(look, &icons::EXTERNAL_LINK, look.texts.open_outside)
        .key("outside")
        .on_press(move |_: &mut App, tx: &mut Tx| drop(tx.open_path(&path)));
    let buttons = row()
        .key("buttons")
        .w_full()
        .gap(8.0)
        .child(spacer())
        .child(outside)
        .child(button(look, look.texts.close, true, true, close).key("close"));
    let body = col()
        .w_full()
        .gap(16.0)
        .child(row().w_full().justify_center().child(shown.key("image")))
        .child(buttons);
    Dialog::new("enlarged", it.name.clone())
        .layer_margin(size::DIALOG_MARGIN)
        .open(true)
        .width(wide + 40.0)
        .fit()
        .body_padded(true)
        .on_close(close)
        .child(body)
        .build(&look.theme.kit, layer);
}

pub fn diagram_dialog(app: &App, look: &Look, (width, height): (f32, f32), layer: &mut Vec<El>) {
    let Some(source) = &app.enlarged_diagram else { return };
    let space = [width - AROUND.0, height - AROUND.1].map(|it| it.max(120.0));
    let Some(drawn) = crucible_kit::diagram(&look.theme, source, space) else { return };
    Dialog::new("diagram", look.texts.diagram)
        .layer_margin(size::DIALOG_MARGIN)
        .open(true)
        .width(drawn.size[0].clamp(320.0, space[0]) + 40.0)
        .fit()
        .body_padded(true)
        .on_close(|app: &mut App| app.enlarged_diagram = None)
        .child(row().w_full().justify_center().child(drawn.el))
        .build(&look.theme.kit, layer);
}

/// How large an image is beside what is written.
const TILE: f32 = 64.0;

fn tile(app: &App, look: &Look, it: &Attachment) -> El {
    let face = row()
        .size(TILE, TILE)
        .center()
        .radius(size::CONTROL_RADIUS)
        .clip_rounded(size::CONTROL_RADIUS)
        .fill(look.theme.t.background)
        .border(1.0, look.theme.t.border)
        .role("img")
        .label(it.name.clone())
        .help(it.name.clone());
    match app.pictures.get(&it.path).as_ref().filter(|it| it.error().is_none()) {
        Some(image) => face.pixels_fit(image.pixels(), SurfaceFit::Fill),
        None => {
            face.child(icon(&icons::IMAGE, size::ICON).color(look.theme.t.muted_foreground).a11y_hidden())
        }
    }
}

/// What the message being written has, each with a button to take it away.
pub fn attached(app: &App, look: &Look) -> Option<El> {
    let files = app.attached();
    if files.is_empty() && !app.attaching() {
        return None;
    }
    let away = |it: &Attachment| {
        let path = it.path.clone();
        let label = format!("{}: {}", look.texts.remove, it.name);
        Button::sign(&icons::X, &label).size(Size::Xs).build(look, move |app: &mut App| app.detach(&path))
    };
    let entries = files.iter().enumerate().map(|(index, it)| {
        let entry = row().key(index.to_string()).center_y();
        if it.image && app.elsewhere().is_none() {
            // The picture shows through around the button that takes it away.
            let away = away(it).key("remove").fill(Color::BLACK.alpha(0.65)).absolute(TILE - 29.0, 5.0);
            return entry.size(TILE, TILE).child(opened(tile(app, look, it), it).key("shown")).child(away);
        }
        let name = text(it.name.clone()).font(font::UI_MEDIUM).color(look.theme.t.foreground);
        let shown = row().key("shown").gap(3.0).min_w(0.0).shrink().center_y().help(it.path.clone());
        entry
            .max_w(260.0)
            .child(shown.child(file_sign(look, &it.name, 14.0)).child(name.truncate().shrink()))
            .child(away(it).key("remove"))
    });
    let pending = app.attaching().then(|| {
        row()
            .key("pending")
            .size(TILE, TILE)
            .center()
            .radius(size::CONTROL_RADIUS)
            .border(1.0, look.theme.t.border)
            .child(working(look, look.theme.t.muted_foreground))
    });
    Some(
        row()
            .key("attached")
            .w_full()
            .px(16.0)
            .pt(16.0)
            .gap(8.0)
            .center_y()
            .flex_wrap()
            .children(entries)
            .children(pending),
    )
}

/// Says if the chosen model would not see the images.
pub fn blind(app: &App, look: &Look) -> Option<El> {
    let model = current(app).filter(|it| it.blind && app.attached().iter().any(|it| it.image))?;
    let note = format!("{} {}", model.name, look.texts.is_blind);
    Some(text(note).key("blind").font(font::SMALL).color(look.theme.attention).wrap().px(16.0).pt(8.0))
}
