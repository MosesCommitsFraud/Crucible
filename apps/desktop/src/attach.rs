//! Files and images that go along with a message.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crucible_kit::{Button, Kind, Look, Size, file, file_sign, picture, working};
use crucible_proto::{Attachment, Failure, ThreadId};
use crucible_theme::{font, icons, size};
use image::ImageEncoder;
use rune::{
    ClipboardContent, Cursor, El, FileDialogOptions, Image, ImageCache, KeyEvent, Keybind, Pixels,
    SurfaceFit, Tx, Waker, col, el, icon, row, text,
};
use rune_kit::Dialog;

use crate::app::App;
use crate::banner::{self, Note, Rank, close};
use crate::drawings;
use crate::link::Given;
use crate::others::Thing;
use crate::picker::current;
use crate::reason::own;
use crate::shortcuts::said_of;
use crate::toasts::Tone;

/// The longest side that is kept in memory, in points and for sharp screens.
const KEPT: (f32, f32) = (340.0, 2.0);

/// The same for an image that is looked at by itself.
const LARGE: (f32, f32) = (1600.0, 2.0);

/// The most letters of a message. Agents take little more at once.
const MOST_LETTERS: usize = 120_000;
/// A longer text that is pasted becomes a file, in bytes.
const LONG_PASTE: usize = 32 * 1024;
const AS_TEXT: &str = "mod+shift+v";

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
        let load = || drawings::from_file(cache, Path::new(path), KEPT);
        Some(shown.entry(path.to_owned()).or_insert_with(load).clone())
    }

    pub fn large(&self, path: &Path, version: &str) -> Option<Image> {
        let cache = self.cache.as_ref()?;
        let mut large = self.large.borrow_mut();
        // The cache only reads a file again once nobody has the old image any more.
        large.take_if(|it| it.0 != path || it.1 != version);
        let load = || (path.to_owned(), version.to_owned(), drawings::from_file(cache, path, LARGE));
        Some(large.get_or_insert_with(load).2.clone())
    }

    /// An image from its bytes, kept while `key` stays the same.
    pub fn held(&self, key: &str, bytes: &std::sync::Arc<[u8]>) -> Option<Image> {
        let cache = self.cache.as_ref()?;
        let mut held = self.held.borrow_mut();
        held.take_if(|it| it.0 != key);
        let load = || (key.to_owned(), drawings::from_bytes(cache, key, bytes, LARGE));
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

    /// One that was painted here, to copy it.
    pub fn of(&self, painted: &Pixels) -> Option<Image> {
        let (wide, high, rgba) = painted.to_rgba()?;
        let mut data = Vec::new();
        let encoder = image::codecs::png::PngEncoder::new(&mut data);
        encoder.write_image(&rgba, wide, high, image::ExtendedColorType::Rgba8).ok()?;
        let image = self.cache.as_ref()?.load(data);
        image.wait().is_ok().then_some(image)
    }

    pub fn enlarged(&self, path: &str) -> Option<Image> {
        let cache = self.cache.as_ref()?;
        let mut enlarged = self.enlarged.borrow_mut();
        enlarged.take_if(|it| it.0 != path);
        let load = || (path.to_owned(), drawings::from_file(cache, Path::new(path), LARGE));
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

/// Whether it can be shown as an image, which is more than agents take.
pub fn can_show(path: &Path) -> bool {
    let end = path.extension().and_then(|it| it.to_str()).map(str::to_lowercase);
    is_image(path) || end.is_some_and(|it| ["svg", "avif", "bmp", "ico"].contains(&it.as_str()))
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
        self.attached.get(&self.takes_files()).map(|it| it.files.as_slice()).unwrap_or_default()
    }

    /// Whether something is still on its way to the daemon.
    pub fn attaching(&self) -> bool {
        self.attached.get(&self.takes_files()).is_some_and(|it| it.pending > 0)
    }

    pub fn attach_files(&mut self, files: &[PathBuf]) {
        for path in files {
            if is_image(path) || self.elsewhere().is_some() {
                self.attach(Given::File(path.clone()));
            } else {
                let draft = self.take_files();
                self.add(draft, plain(path));
            }
        }
    }

    /// Files that were dropped on a thread in the sidebar go into its next message.
    pub fn hand_files(&mut self, thread: ThreadId, files: &[PathBuf]) {
        self.dropping_folders = false;
        let (folders, files): (Vec<_>, Vec<_>) = files.iter().cloned().partition(|it| it.is_dir());
        if !files.is_empty() {
            self.open(thread);
            self.attach_files(&files);
        }
        self.take_folders(&folders);
    }

    /// Folders that were dropped on the sidebar become projects. The last one is left open.
    pub fn take_folders(&mut self, dropped: &[PathBuf]) {
        self.dropping_folders = false;
        for folder in dropped.iter().filter(|it| it.is_dir()) {
            self.add_project(folder);
        }
        if dropped.iter().any(|it| !it.is_dir()) {
            let texts = self.spoken();
            let (said, hint) = (texts.only_folders, texts.drop_on_thread);
            self.say(said.to_owned(), Some(hint.to_owned()), Tone::Good);
        }
    }

    pub fn attach(&mut self, given: Given) {
        let draft = self.take_files();
        if let Some(link) = &self.link {
            let whole = !self.settings.fits_images;
            link.attach(self.attach_as(), given, self.project().map(Thing::Project), whole);
            self.attached.entry(draft).or_default().pending += 1;
            self.stop_holding(self.open);
        }
    }

    /// The daemon has taken an image, or not.
    pub fn taken(&mut self, draft: Option<ThreadId>, result: Result<Attachment, Failure>) {
        let draft = match self.attached_as(draft) {
            Ok(draft) => draft,
            Err(other) => {
                match result {
                    Ok(file) => other.taken(Some(file)),
                    Err(problem) => {
                        other.taken(None);
                        self.problem = Some(problem);
                    }
                }
                return self.save();
            }
        };
        let attached = self.attached.entry(draft).or_default();
        attached.pending = attached.pending.saturating_sub(1);
        match result {
            Ok(attachment) => self.add(draft, attachment),
            Err(problem) => {
                self.problem = Some(problem);
                self.stop_holding(draft);
            }
        }
        self.send_held(draft);
    }

    pub fn add(&mut self, draft: Option<ThreadId>, attachment: Attachment) {
        let files = &mut self.attached.entry(draft).or_default().files;
        if !files.iter().any(|it| it.path == attachment.path) {
            files.push(attachment);
        }
    }

    fn detach(&mut self, path: &str) {
        if let Some(attached) = self.attached.get_mut(&self.takes_files()) {
            attached.files.retain(|it| it.path != path);
            self.stop_holding(self.open);
        }
    }

    /// Says whether the clipboard held something to attach. Text is pasted as always.
    pub fn paste(&mut self, content: &ClipboardContent) -> bool {
        let as_text = std::mem::take(&mut self.pastes_text);
        if !content.files().is_empty() {
            self.attach_files(content.files());
            return true;
        }
        // Text processors also offer a picture of the text.
        match content.image().filter(|_| content.text().is_empty()) {
            Some(image) => self.attach(Given::Pasted(image.png().to_vec())),
            None => {
                let text = content.text();
                return (!as_text && (self.offer_keys(text) || self.paste_as_file(text)))
                    || self.paste_text(text);
            }
        }
        true
    }

    /// With Shift, long text stays text.
    pub fn paste_key(&mut self, key: &KeyEvent, tx: &mut Tx) -> bool {
        let keeps = Keybind::new(AS_TEXT).matches_tx(key, tx);
        if keeps {
            self.pastes_text = true;
            tx.request_paste();
        }
        keeps
    }

    pub fn paste_as_file(&mut self, text: &str) -> bool {
        if text.len() < LONG_PASTE || self.link.is_none() {
            return false;
        }
        let taken = |name: &str| self.attached().iter().any(|it| it.name.eq_ignore_ascii_case(name));
        let mut names = (2..).map(|it| format!("pasted-text-{it}.txt"));
        let first = Some("pasted-text.txt".to_owned()).filter(|it| !taken(it));
        let Some(name) = first.or_else(|| names.find(|it| !taken(it))) else { return false };
        self.became_file = Some((self.open, name.clone()));
        self.attach(Given::Text(name, text.to_owned()));
        true
    }

    /// How many letters a message has more than an agent takes at once.
    pub fn too_long(&self) -> Option<usize> {
        let written = &self.draft().text;
        // Most of the time counting them all would be for nothing.
        if written.len() <= MOST_LETTERS || self.question().is_some() {
            return None;
        }
        written.trim().chars().count().checked_sub(MOST_LETTERS).filter(|it| *it > 0)
    }

    pub fn pick_files(&mut self, tx: &mut Tx) {
        tx.open_files(FileDialogOptions::default(), |app: &mut App, chosen, _| match chosen {
            Ok(Some(files)) => app.attach_files(&files),
            Ok(None) => {}
            Err(error) => app.problem = Some(own(&error)),
        });
    }
}

/// What keeps the message from being sent until it is shorter.
pub fn too_long(app: &App, look: &Look) -> Option<Note> {
    let texts = look.texts;
    let over = texts.grouped(app.too_long()? as u64);
    let about = texts.prompt_too_long_detail.replacen("{most}", &texts.grouped(MOST_LETTERS as u64), 1);
    let sign = (&icons::ALERT_CIRCLE, look.theme.t.destructive);
    let note = Note::new("too-long", sign, texts.prompt_too_long.replacen("{over}", &over, 1));
    Some(note.rank(Rank::Fails).detail(about))
}

/// That a long text went along as a file, for as long as it does.
pub fn became_file(app: &App, look: &Look) -> Option<Note> {
    let (thread, name) = app.became_file.as_ref()?;
    let there = app.attaching() || app.attached().iter().any(|it| it.name == *name);
    if *thread != app.open || !there {
        return None;
    }
    let texts = look.texts;
    let keys = said_of(&Keybind::new(AS_TEXT), texts).unwrap_or_default();
    let about = texts.long_paste_detail.replacen("{keys}", &keys, 1);
    let away = close(look, "dismiss", texts.close).on_press(|app: &mut App| app.became_file = None);
    let note = Note::new(
        "became-file",
        banner::plain(look, &icons::FILE_TEXT),
        texts.long_paste.replacen("{}", name, 1),
    );
    Some(note.rank(Rank::Warns).detail(about).acts(vec![away]))
}

/// Lies over the conversation while files are held above it.
pub fn drop_here(app: &App, look: &Look, (wide, high): (f32, f32)) -> Option<El> {
    let t = &look.theme.t;
    let said = row()
        .role("status")
        .gap(8.0)
        .px(16.0)
        .py(10.0)
        .center_y()
        .radius(20.0)
        .fill(t.background.alpha(0.95))
        .border(1.0, t.primary.alpha(0.25))
        .child(icon(&icons::PAPERCLIP, size::ICON).color(t.primary).a11y_hidden())
        .child(text(look.texts.drop_to_attach).font(font::UI_MEDIUM).color(t.foreground));
    let field = col()
        .key("drop-here")
        .absolute(8.0, 8.0)
        .size(wide - 16.0, high - 16.0)
        .center()
        .radius(16.0)
        .fill(t.primary.alpha(0.035))
        .border(2.0, t.primary.alpha(0.6))
        .border_dash(6.0, 4.0)
        .child(said);
    app.dropping.then_some(field)
}

/// A press shows it in full size.
fn opened(shown: El, it: &Attachment) -> El {
    let image = it.clone();
    shown
        .cursor(Cursor::Pointer)
        .role("button")
        .focusable(true)
        .on_press(move |app: &mut App| app.enlarge(image.clone()))
}

/// One of them, as in a message.
pub fn shown(app: &App, look: &Look, it: &Attachment, height: f32) -> El {
    if it.image && app.elsewhere().is_none() {
        picture(look, &it.name, app.pictures.get(&it.path).as_ref(), height)
    } else {
        file(look, &it.path)
    }
}

/// How much of the window stays visible around a diagram.
const AROUND: (f32, f32) = (96.0, 200.0);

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
const THUMB: f32 = 22.0;
/// The most of a name.
const NAME: f32 = 150.0;

fn tile(app: &App, look: &Look, it: &Attachment) -> El {
    let face = row()
        .size(THUMB, THUMB)
        .center()
        .radius(6.0)
        .clip_rounded(6.0)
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

/// What goes along with the message: one chip each, in the line with what sends it.
pub fn attached(app: &App, look: &Look) -> Vec<El> {
    let t = &look.theme.t;
    let chip = |key: String| {
        row()
            .key(key)
            .h(size::SEND)
            .px(5.0)
            .gap(6.0)
            .center_y()
            .radius(10.0)
            .fill(t.foreground.alpha(0.05))
            .hover(t.foreground.alpha(0.03))
    };
    let entries = app.attached().iter().enumerate().map(|(index, it)| {
        let film = crate::previews::tile(app, look, &it.path, [size::TARGET; 2]);
        let pictured = it.image && app.elsewhere().is_none();
        let sign = match film {
            _ if pictured => tile(app, look, it),
            Some(film) => film.radius(6.0).clip_rounded(6.0),
            None => row().size(THUMB, THUMB).center().child(file_sign(look, &it.name, 14.0)),
        };
        let name = text(it.name.clone()).key("name").font(font::SMALL).color(t.foreground);
        let shown = row().key("shown").h(size::TARGET).gap(6.0).center_y().help(it.path.clone());
        let shown = shown.child(sign.key("sign")).child(name.truncate().max_w(NAME));
        let path = it.path.clone();
        let label = format!("{}: {}", look.texts.remove, it.name);
        let away = Button::sign(&icons::X, &label).kind(Kind::GhostMuted).size(Size::Xs);
        let away =
            away.build(look, move |app: &mut App| app.detach(&path)).key("remove").group_opacity(0.0, 1.0);
        // It lies over the end, which fades below it, so that the chip stays as wide as it is.
        let ground = look.theme.composer;
        let fade = el()
            .key("fade")
            .w(18.0)
            .h_full()
            .linear_gradient(std::f32::consts::FRAC_PI_2, [(0.0, ground.alpha(0.0)), (1.0, ground)]);
        let fade = fade.group_opacity(0.0, 1.0);
        let solid = row().key("solid").h_full().pr(3.0).center_y().child(
            el().key("ground").absolute(0.0, 0.0).w_full().h_full().fill(ground).group_opacity(0.0, 1.0),
        );
        let end = row()
            .key("end")
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .justify_end()
            .child(fade)
            .child(solid.child(away));
        let shown = if pictured { opened(shown, it) } else { shown };
        chip(index.to_string()).pr(9.0).clip_rounded(10.0).hover_group().child(shown).child(end)
    });
    let pending = app.attaching().then(|| {
        let sign = working(look, t.muted_foreground);
        chip("pending".into()).child(row().size(THUMB, THUMB).center().child(sign))
    });
    entries.chain(pending).collect()
}

/// Says if the chosen model would not see the images.
pub fn blind(app: &App, look: &Look) -> Option<El> {
    let model = current(app).filter(|it| it.blind && app.attached().iter().any(|it| it.image))?;
    let note = format!("{} {}", model.name, look.texts.is_blind);
    Some(text(note).key("blind").font(font::SMALL).color(look.theme.attention).wrap().px(14.0).pt(8.0))
}
