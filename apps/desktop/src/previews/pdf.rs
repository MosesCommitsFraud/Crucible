//! The pages of a PDF, drawn by the system. The measures are those of DevBench, see tools/licenses.toml.

#[cfg_attr(windows, path = "pdf/windows.rs")]
#[cfg_attr(target_os = "macos", path = "pdf/macos.rs")]
#[cfg_attr(not(any(windows, target_os = "macos")), path = "pdf/none.rs")]
mod system;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender, channel};

use crucible_kit::{Kind, Look, Size, spinner, zoom_button, zoom_scale, zoom_strip};
use crucible_theme::{font, icons};
use rune::{Color, El, GrowthSpec, Image, ImageCache, SurfaceFit, Tx, Waker, col, el, row, text};

use crate::app::App;
use crate::point::On;

pub use system::DRAWS;

/// Between the pages, and around them.
const GAP: f32 = 16.0;
const RANGE: (f32, f32) = (0.25, 3.0);
const STEP: f32 = 0.25;
/// Pages are drawn for sharp screens, but not larger than this.
const SHARP: f32 = 2.0;
const DOTS: f32 = 8.0 * 1024.0 * 1024.0;
/// So many drawn pages are kept.
const KEPT: usize = 12;
const LONGEST: usize = 2000;

const SCROLLS: &str = "pdf-pages";

/// A page as the system gives it.
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
enum Drawn {
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    File(Vec<u8>),
    #[cfg_attr(windows, allow(dead_code))]
    Dots(u32, u32, Vec<u8>),
}

enum Heard {
    /// How large the pages are, in points. `None` if it cannot be opened.
    Opened(Option<Vec<[f32; 2]>>),
    Page(usize, Option<Drawn>),
}

pub struct Pdf {
    ask: Sender<(usize, u32)>,
    heard: Receiver<Heard>,
    cache: ImageCache,
    sizes: Option<Vec<[f32; 2]>>,
    failed: bool,
    /// Pages that the system cannot draw.
    refused: HashSet<usize>,
    pages: HashMap<usize, Image>,
    /// How wide each page was asked for last. Filled while drawing, since only then is known what is needed.
    asked: RefCell<HashMap<usize, u32>>,
    /// As wide as there is room for it without one.
    zoom: Option<f32>,
    /// How far down it is.
    top: f32,
    ready: usize,
}

impl Pdf {
    pub fn open(path: &Path, waker: Option<&Waker>) -> Self {
        let (ask, asked) = channel();
        let (say, heard) = channel();
        let waker = waker.cloned().unwrap_or_else(|| std::sync::Arc::new(|| {}));
        let cache = ImageCache::new(waker.clone());
        let path = path.to_owned();
        std::thread::spawn(move || {
            work(&path, &asked, &|it| {
                let _ = say.send(it);
                waker();
            });
        });
        Self::new(ask, heard, cache)
    }

    fn new(ask: Sender<(usize, u32)>, heard: Receiver<Heard>, cache: ImageCache) -> Self {
        Self {
            ask,
            heard,
            cache,
            sizes: None,
            failed: false,
            refused: HashSet::new(),
            pages: HashMap::new(),
            asked: RefCell::default(),
            zoom: None,
            top: 0.0,
            ready: 0,
        }
    }

    /// Whether something has arrived since.
    pub fn arrived(&mut self) -> bool {
        let mut new = false;
        while let Ok(heard) = self.heard.try_recv() {
            new = true;
            self.hear(heard);
        }
        let ready = self.pages.values().filter(|it| it.is_ready()).count();
        new | (std::mem::replace(&mut self.ready, ready) != ready)
    }

    fn hear(&mut self, heard: Heard) {
        match heard {
            Heard::Opened(sizes) => (self.failed, self.sizes) = (sizes.is_none(), sizes),
            Heard::Page(at, Some(drawn)) => {
                let image = match drawn {
                    Drawn::File(bytes) => self.cache.load(bytes),
                    Drawn::Dots(width, height, dots) => self.cache.rgba(width, height, dots),
                };
                self.pages.insert(at, image);
            }
            Heard::Page(at, None) => {
                self.refused.insert(at);
                // The others are shown all the same.
                self.failed = self.sizes.as_ref().is_none_or(|it| self.refused.len() >= it.len());
            }
        }
    }

    fn scale(&self, room: f32) -> f32 {
        let wide = self.sizes.as_ref().and_then(|it| it.first()).map_or(1.0, |it| it[0]);
        self.zoom.unwrap_or_else(|| (room - 2.0 * GAP).max(1.0) / wide)
    }

    /// Where each page begins, and where the last one ends.
    fn tops(&self, room: f32) -> Vec<f32> {
        let scale = self.scale(room);
        let mut at = GAP;
        let mut tops = vec![at];
        for size in self.sizes.iter().flatten() {
            at += size[1] * scale + GAP;
            tops.push(at);
        }
        tops
    }

    /// The first page of which something can be seen.
    fn current(&self, room: f32) -> usize {
        let tops = self.tops(room);
        tops.iter().skip(1).position(|it| *it > self.top + GAP + 1.0).unwrap_or_default()
    }

    /// Makes it larger or smaller, with the same place at the top.
    fn zoom_to(&mut self, zoom: Option<f32>, room: f32, tx: &mut Tx) {
        let (page, before) = (self.current(room), self.scale(room));
        let below = self.top - self.tops(room)[page];
        self.zoom = zoom;
        // The gap above a page stays as it is.
        let grown = if below > 0.0 { self.scale(room) / before } else { 1.0 };
        let top = self.tops(room)[page] + below * grown;
        tx.scroll_to_instant(SCROLLS, 0.0, top.max(0.0));
    }

    fn go_to(&self, page: usize, room: f32, tx: &mut Tx) {
        let top = self.tops(room).get(page).copied().unwrap_or(GAP);
        tx.scroll_to_instant(SCROLLS, 0.0, top - GAP);
    }

    /// Asks for a page of this width, unless it is there or on its way.
    fn need(&self, at: usize, [wide, high]: [f32; 2]) {
        let sharp = SHARP.min((DOTS / (wide * high)).sqrt());
        let wide = (wide * sharp).ceil() as u32;
        if self.asked.borrow_mut().insert(at, wide) != Some(wide) {
            let _ = self.ask.send((at, wide));
        }
    }

    /// Lets the pages go that are far away from those in sight, from `first` to `last`.
    fn thin(&mut self, first: usize, last: usize) {
        let away = |it: &usize| first.saturating_sub(*it).max(it.saturating_sub(last));
        while self.pages.len() > KEPT {
            let far = self.pages.keys().copied().max_by_key(away).filter(|it| away(it) > 0);
            let Some(far) = far else { return };
            self.pages.remove(&far);
            self.asked.get_mut().remove(&far);
        }
    }
}

/// Draws what is asked for, and of several sizes of a page only the last.
fn work(path: &Path, asked: &Receiver<(usize, u32)>, say: &dyn Fn(Heard)) {
    let Some(document) = system::Document::open(path) else { return say(Heard::Opened(None)) };
    let sizes = document.sizes(LONGEST);
    if sizes.is_empty() {
        return say(Heard::Opened(None));
    }
    say(Heard::Opened(Some(sizes)));
    let mut waiting: Vec<(usize, u32)> = Vec::new();
    loop {
        if waiting.is_empty() {
            let Ok(it) = asked.recv() else { return };
            waiting.push(it);
        }
        for it in asked.try_iter() {
            waiting.retain(|other| other.0 != it.0);
            waiting.push(it);
        }
        // What was asked for last is what is in sight.
        if let Some((at, wide)) = waiting.pop() {
            say(Heard::Page(at, document.draw(at, wide)));
        }
    }
}

fn on(act: impl Fn(&mut Pdf, &mut Tx) + 'static) -> impl Fn(&mut App, &mut Tx) + 'static {
    move |app: &mut App, tx: &mut Tx| {
        if let Some(pdf) = app.previews.pdf() {
            act(pdf, tx);
        }
    }
}

pub fn view(app: &App, pdf: &Pdf, path: &str, look: &Look, room: f32) -> El {
    let texts = look.texts;
    if pdf.failed {
        return super::unseen(look, &texts.save_to_open.replacen("{}", texts.pdf_unopened, 1));
    }
    let Some(sizes) = &pdf.sizes else {
        return col().key("pdf").w_full().grow(1.0).center().child(spinner(
            look,
            16.0,
            look.theme.t.muted_foreground,
        ));
    };
    let (count, current, scale) = (sizes.len(), pdf.current(room), pdf.scale(room));
    let said = format!("{} / {}", current + 1, (texts.pdf_pages)(count));
    let named =
        if pdf.zoom.is_some() { format!("{}%", (scale * 100.0).round()) } else { texts.pdf_fit.to_owned() };
    let step =
        move |by: f32| on(move |pdf, tx| pdf.zoom_to(Some((scale + by).clamp(RANGE.0, RANGE.1)), room, tx));
    let (smaller, larger) = (scale > RANGE.0, scale < RANGE.1);
    let point = crate::point::button(app, look, Kind::Ghost).size(Size::Xs);
    let buttons = vec![
        point.build(look, App::toggle_pointing).key("point"),
        zoom_button(
            look,
            "before",
            &icons::CHEVRON_UP,
            texts.pdf_before,
            current > 0,
            on(move |pdf, tx| {
                pdf.go_to(current.saturating_sub(1), room, tx);
            }),
        ),
        zoom_button(
            look,
            "after",
            &icons::CHEVRON_DOWN,
            texts.pdf_after,
            current + 1 < count,
            on(move |pdf, tx| pdf.go_to(current + 1, room, tx)),
        ),
        zoom_button(look, "out", &icons::MINUS, texts.zoom_out, smaller, step(-STEP)),
        zoom_scale(look, &named, 56.0),
        zoom_button(look, "in", &icons::PLUS, texts.zoom_in, larger, step(STEP)),
        zoom_button(
            look,
            "fit",
            &icons::SCAN,
            texts.pdf_fit,
            true,
            on(move |pdf, tx| {
                pdf.zoom_to(None, room, tx);
            }),
        ),
    ];
    let t = &look.theme.t;
    let widest = sizes.iter().map(|it| it[0]).fold(0.0, f32::max) * scale;
    let (own, path) = (look.clone(), path.to_owned());
    let usual = sizes[0][1] * scale + GAP;
    let pages = col()
        .key("pages")
        .w_full()
        .min_w(widest + 2.0 * GAP)
        .pt(GAP)
        .growth(GrowthSpec::default())
        .virtual_rows(
            count,
            usual,
            |_: &App, at| format!("page-{at}").into(),
            move |app: &App, at| page(app, at, scale, &path, &own),
        );
    let scrolls = col()
        .key(SCROLLS)
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .fill(t.muted.alpha(t.muted.a * 0.4))
        .scroll_xy()
        .on_scroll_offset_state(move |app: &mut App, at, tx| {
            let Some(pdf) = app.previews.pdf() else { return tx.live_only() };
            let before = pdf.current(room);
            pdf.top = at.offset[1];
            let now = pdf.current(room);
            let end = pdf.top + at.viewport[1];
            let last = pdf.tops(room).iter().rposition(|it| *it < end).unwrap_or(now);
            pdf.thin(now, last.max(now));
            if now == before {
                tx.live_only();
            }
        })
        .child(pages);
    let cut = (count == LONGEST).then(|| {
        let said =
            text(texts.pdf_long).font(font::SMALL).color(t.muted_foreground).wrap().min_w(0.0).shrink();
        row().key("cut").w_full().px(12.0).py(8.0).role("status").child(said)
    });
    let strip = zoom_strip(look, &said, buttons);
    col().key("pdf").w_full().grow(1.0).min_h(0.0).child(strip).children(cut).child(scrolls)
}

/// White until it is drawn.
fn page(app: &App, at: usize, scale: f32, path: &str, look: &Look) -> El {
    let shown = app.previews.shown.borrow();
    let Some(super::What::Pdf(pdf)) = shown.as_ref().map(|it| &it.what) else { return el() };
    let size = pdf.sizes.as_ref().and_then(|it| it.get(at)).copied().unwrap_or([1.0, 1.0]);
    let [wide, high] = size.map(|it| it * scale);
    pdf.need(at, [wide, high]);
    let face = el()
        .key("face")
        .size(wide, high)
        .fill(Color::WHITE)
        .shadow(1.0, 2.0, Color::BLACK.alpha(0.05))
        .role("img")
        .label(look.texts.pdf_page.replacen("{}", &(at + 1).to_string(), 1));
    let face = match pdf.pages.get(&at).filter(|it| it.is_ready()) {
        Some(image) => face.pixels_fit(image.pixels(), SurfaceFit::Fill),
        None => face,
    };
    let on = On::Page(path.to_owned(), Some(at));
    let face = face.children(crate::point::over(app, look, on, None, [wide, high]));
    row().w_full().h(high + GAP).px(GAP).pb(GAP).justify_center().child(face)
}

#[cfg(all(test, any(windows, target_os = "macos")))]
impl App {
    /// How many pages of the shown document are drawn.
    pub fn previewed_pages(&self) -> usize {
        match self.previews.shown.borrow().as_ref().map(|it| &it.what) {
            Some(super::What::Pdf(it)) => it.ready,
            _ => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pdf(pages: usize) -> Pdf {
        let (ask, _) = channel();
        let (say, heard) = channel();
        say.send(Heard::Opened(Some(vec![[100.0, 100.0]; pages]))).unwrap();
        let mut pdf = Pdf::new(ask, heard, ImageCache::new(std::sync::Arc::new(|| {})));
        assert!(pdf.arrived());
        pdf
    }

    #[test]
    fn a_page_that_cannot_be_drawn_leaves_the_others() {
        let mut pdf = pdf(3);
        pdf.hear(Heard::Page(1, None));
        assert!(!pdf.failed);
        pdf.hear(Heard::Page(0, None));
        pdf.hear(Heard::Page(2, None));
        assert!(pdf.failed, "nothing of it can be shown");
    }

    #[test]
    fn pages_in_sight_are_not_let_go() {
        let mut pdf = pdf(100);
        for at in 0..KEPT + 8 {
            pdf.hear(Heard::Page(at, Some(Drawn::Dots(1, 1, vec![0; 4]))));
        }
        pdf.thin(8, KEPT + 7);
        assert!((8..KEPT + 8).all(|it| pdf.pages.contains_key(&it)));
        assert_eq!(pdf.pages.len(), KEPT);
    }
}
