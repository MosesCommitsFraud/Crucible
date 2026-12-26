//! Pages of HTML that agents drew for a conversation. The daemon draws them as pictures, as wide and in the colours
//! as they are shown here.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

use crucible_chat::{Page, PagePart};
use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::{Blob, Failure, HtmlPage};
use crucible_theme::{Theme, icons, size};
use rune::{Color, El, ScrollSpec, Tx, col, el, row};
use rune_kit::Dialog;

use crate::app::App;
use crate::point::{self, On};

/// The window changes its size in many small steps. Only every so many points a page is drawn anew.
const STEP: f32 = 8.0;
/// So many drawings are kept.
const MOST: usize = 24;

/// How a page is asked for.
#[derive(Clone, Debug, PartialEq)]
pub struct Asked {
    pub path: String,
    pub width: u32,
    pub colors: BTreeMap<String, String>,
    pub dark: bool,
    /// It is a file of the user.
    pub file: bool,
    /// Which drawing this is.
    pub mark: u64,
}

enum Known {
    Asked,
    Drawn { width: f32, height: f32, parts: Vec<Arc<[u8]>> },
    Failed,
}

#[derive(Default)]
pub struct Pages {
    /// Filled while drawing, since only then is known how wide they are.
    known: RefCell<HashMap<u64, Known>>,
    /// The last drawing of each page, which stands there until the next has come.
    last: RefCell<HashMap<String, u64>>,
    /// The pages that are being drawn.
    asked: RefCell<HashSet<String>>,
}

impl Pages {
    /// Whether this drawing is to be asked for now. One comes after the other, also while the window is made wider.
    fn begin(&self, path: &str, mark: u64) -> bool {
        let (mut known, mut last) = (self.known.borrow_mut(), self.last.borrow_mut());
        if !self.asked.borrow_mut().insert(path.to_owned()) {
            return false;
        }
        if known.len() >= MOST {
            // What stands there until the next has come is still needed.
            let shown: HashSet<u64> = last.values().copied().collect();
            known.retain(|mark, it| matches!(it, Known::Asked) || shown.contains(mark));
        }
        known.insert(mark, Known::Asked);
        last.entry(path.to_owned()).or_insert(mark);
        true
    }

    fn arrived(&mut self, path: &str, mark: u64, drawn: Known) {
        self.asked.get_mut().remove(path);
        self.known.get_mut().insert(mark, drawn);
        self.last.get_mut().insert(path.to_owned(), mark);
    }
}

/// The one in full size.
#[derive(Clone, Debug, PartialEq)]
pub struct Enlarged {
    pub page: HtmlPage,
    /// In percent.
    pub zoom: u16,
}

impl App {
    /// The page as it was drawn last. What is missing is asked for.
    pub fn page(&self, look: &Look, page: &HtmlPage, wide: f32) -> Page {
        self.drawing(look, page, None, wide)
    }

    /// A file of the user in the same way, as it is in this `version`.
    pub fn page_of_file(&self, look: &Look, page: &HtmlPage, version: &str, wide: f32) -> Page {
        self.drawing(look, page, Some(version), wide)
    }

    fn drawing(&self, look: &Look, page: &HtmlPage, version: Option<&str>, wide: f32) -> Page {
        let width = ((wide / STEP).floor() * STEP).max(STEP);
        let mark = mark((&page.path, version), width, &look.theme);
        let missing = !self.pages.known.borrow().contains_key(&mark);
        if missing
            && let (Some(link), Some(thread)) = (&self.link, self.open)
            && self.pages.begin(&page.path, mark)
        {
            let (path, dark) = (page.path.clone(), look.theme.dark);
            link.draw_page(
                thread,
                Asked {
                    path,
                    width: width as u32,
                    colors: colors(&look.theme),
                    dark,
                    file: version.is_some(),
                    mark,
                },
            );
        }
        let (known, last) = (self.pages.known.borrow(), self.pages.last.borrow());
        let shown =
            if matches!(known.get(&mark), Some(Known::Asked) | None) { last.get(&page.path) } else { None };
        match known.get(shown.unwrap_or(&mark)) {
            Some(Known::Drawn { width, height, parts }) => {
                let shown = parts.iter().enumerate().map(|(at, bytes)| PagePart {
                    image: self.pictures.part(&format!("{}-{at}", shown.unwrap_or(&mark)), bytes),
                });
                Page::Drawn { width: *width, height: *height, parts: shown.collect() }
            }
            Some(Known::Failed) => Page::Failed,
            _ => Page::Waiting,
        }
    }

    pub fn page_drawn(&mut self, asked: Asked, drawn: Result<(Vec<Blob>, u32), Failure>) {
        let known = match drawn {
            Ok((parts, height)) => Known::Drawn {
                width: asked.width as f32,
                height: height as f32,
                parts: parts.into_iter().map(|it| it.0.into()).collect(),
            },
            Err(_) => Known::Failed,
        };
        self.pages.arrived(&asked.path, asked.mark, known);
    }

    pub fn forget_pages(&mut self) {
        self.pages.known.get_mut().retain(|_, it| matches!(it, Known::Asked));
        self.pages.last.get_mut().clear();
    }
}

/// Of the page with this path, in a version if it is a file.
fn mark(path: (&str, Option<&str>), width: f32, theme: &Theme) -> u64 {
    let mut mark = DefaultHasher::new();
    path.hash(&mut mark);
    (width as u32, theme.dark).hash(&mut mark);
    for (_, color) in named(theme) {
        [color.r, color.g, color.b].map(f32::to_bits).hash(&mut mark);
    }
    mark.finish()
}

/// The colours of the window by the names that pages know them by. The others have fixed ones.
fn named(theme: &Theme) -> [(&'static str, Color); 30] {
    let t = &theme.t;
    [
        ("background", t.background),
        ("foreground", t.foreground),
        ("muted", t.muted),
        ("muted-foreground", t.muted_foreground),
        ("card", t.card),
        ("card-foreground", t.foreground),
        ("popover", t.popover),
        ("popover-foreground", t.foreground),
        ("secondary", t.secondary),
        ("secondary-foreground", t.secondary_foreground),
        ("border", t.border),
        ("input", t.input),
        ("ring", t.ring),
        ("primary", t.primary),
        ("primary-foreground", t.primary_foreground),
        // The colour of the brand. What Crucible calls so is the ground of what is under the pointer.
        ("accent", t.primary),
        ("accent-foreground", t.primary_foreground),
        ("accent-surface", t.accent),
        ("accent-surface-foreground", t.accent_foreground),
        ("destructive", t.destructive),
        ("destructive-foreground", t.destructive_foreground),
        ("destructive-surface", t.destructive_surface),
        ("warning", t.warning),
        ("warning-foreground", t.warning_foreground),
        ("warning-surface", t.warning_surface),
        ("success", t.success),
        ("success-foreground", t.success_foreground),
        ("info", t.info),
        ("info-foreground", t.info_foreground),
        ("chart-1", t.primary),
    ]
}

fn colors(theme: &Theme) -> BTreeMap<String, String> {
    let code = [("code-background", theme.t.code), ("code-foreground", theme.t.code_foreground)];
    named(theme).into_iter().chain(code).map(|(name, color)| (name.to_owned(), css(color))).collect()
}

fn css(color: Color) -> String {
    let [r, g, b] = [color.r, color.g, color.b].map(|it| {
        let it = it.clamp(0.0, 1.0);
        let it = if it <= 0.003_130_8 { it * 12.92 } else { 1.055 * it.powf(1.0 / 2.4) - 0.055 };
        (it * 255.0).round() as u8
    });
    if color.a >= 1.0 {
        format!("#{r:02x}{g:02x}{b:02x}")
    } else {
        format!("rgb({r} {g} {b} / {:.3})", color.a)
    }
}

/// The widest a page is shown in full size, with its sides.
const WIDEST: f32 = 1176.0;
const SIDE: f32 = 16.0;
const ZOOMS: (u16, u16, u16) = (50, 200, 25);

pub fn dialog(app: &App, look: &Look, (width, height): (f32, f32), layer: &mut Vec<El>) {
    let Some(Enlarged { page, zoom }) = &app.enlarged_page else { return };
    let texts = look.texts;
    let wide = (width * 0.92).min(WIDEST);
    let inner = wide - 2.0 * SIDE;
    let shown = app.page(look, page, inner * 100.0 / f32::from(*zoom));
    let high = match &shown {
        Page::Drawn { width, height, .. } => Some(height * inner / width.max(1.0)),
        _ => None,
    };
    let shown = crucible_chat::page(look, page, shown, inner);
    let on = On::Page(page.path.clone(), None);
    let over = high.and_then(|high| point::over(app, look, on, None, [inner, high]));
    let shown = el().w(inner).child(shown).children(over);
    let high = (height * 0.86).min(height - 160.0).max(120.0);
    let sheet =
        col().key("sheet").w_full().max_h(high).scroll(ScrollSpec::default()).padding(SIDE).child(shown);
    let turn = |up: bool| {
        move |app: &mut App, _: &mut Tx| {
            if let Some(it) = &mut app.enlarged_page {
                let next = if up { it.zoom + ZOOMS.2 } else { it.zoom - ZOOMS.2 };
                it.zoom = next.clamp(ZOOMS.0, ZOOMS.1);
            }
        }
    };
    let sign =
        |glyph, said, off: bool| Button::sign(glyph, said).kind(Kind::Ghost).size(Size::Sm).enabled(!off);
    let percent = format!("{zoom}%");
    let reset = Button::new(&percent).help(texts.browser_zoom_reset).kind(Kind::Ghost).size(Size::Sm);
    let reset = reset.build(look, |app: &mut App, _: &mut Tx| {
        if let Some(it) = &mut app.enlarged_page {
            it.zoom = 100;
        }
    });
    let below = row().key("below").w_full().px(SIDE).pb(8.0).center_y().justify_center().child(
        row()
            .key("zoom")
            .gap(4.0)
            .center_y()
            .child(
                point::button(app, look, Kind::Ghost)
                    .size(Size::Sm)
                    .build(look, App::toggle_pointing)
                    .key("point"),
            )
            .child(sign(&icons::MINUS, texts.zoom_out, *zoom <= ZOOMS.0).build(look, turn(false)).key("out"))
            .child(reset.key("reset"))
            .child(sign(&icons::PLUS, texts.zoom_in, *zoom >= ZOOMS.1).build(look, turn(true)).key("in")),
    );
    let dialog = Dialog::new("page", page.title.clone())
        .layer_margin(size::DIALOG_MARGIN)
        .open(true)
        .width(wide)
        .fit()
        .on_close(|app: &mut App| {
            if !app.stop_pointing() {
                app.enlarged_page = None;
            }
        })
        .child(col().w_full().gap(8.0).child(sheet).child(below));
    crate::sheet::over(dialog, look, layer);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_is_drawn_once_at_a_time_and_the_one_in_sight_stays() {
        let mut pages = Pages::default();
        let drawn = || Known::Drawn { width: 1.0, height: 1.0, parts: Vec::new() };
        assert!(pages.begin("a", 1) && !pages.begin("a", 2) && pages.begin("b", 3));
        pages.arrived("a", 1, drawn());
        // Another size of it, twice in a row.
        assert!(pages.begin("a", 2) && !pages.begin("a", 4));
        pages.arrived("a", 2, drawn());
        for it in 10..100 {
            assert!(pages.begin("c", it));
            pages.arrived("c", it, drawn());
        }
        assert!(pages.known.borrow().len() <= MOST + 3);
        assert!(matches!(pages.known.borrow().get(&2), Some(Known::Drawn { .. })), "it is still shown");
    }

    #[test]
    fn pages_get_the_colours_as_css() {
        assert_eq!(css(Color::srgb(0x34_6b_f1)), "#346bf1");
        assert_eq!(css(Color::WHITE.alpha(0.5)), "rgb(255 255 255 / 0.500)");
    }
}
