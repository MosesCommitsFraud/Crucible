//! Pages of HTML that the agent drew: charts, diagrams, mock-ups.

use crucible_kit::{Button, Kind, Look, Size, mosaic};
use crucible_proto::{HtmlPage, Item, ItemId, ItemKind};
use crucible_theme::{font, icons};
use rune::{El, Image, SurfaceFit, Tx, col, el, row, text};

use crate::view::Rows;

/// One of the pictures of a page, from the top down.
pub struct PagePart {
    pub image: Option<Image>,
}

/// How far a page is.
pub enum Page {
    Waiting,
    Failed,
    /// Drawn for this width, of which it is a multiple of that high.
    Drawn {
        width: f32,
        height: f32,
        parts: Vec<PagePart>,
    },
}

/// So much of a page is one picture.
const PART: f32 = 1000.0;

/// The page, `wide` points wide.
pub fn page(look: &Look, page: &HtmlPage, shown: Page, wide: f32) -> El {
    let place = col().key("page").w(wide).role("img").label(page.title.clone());
    match shown {
        Page::Drawn { width, height, parts } => {
            let scale = wide / width.max(1.0);
            let parts = parts.into_iter().enumerate().map(|(at, part)| {
                let high = (height - at as f32 * PART).clamp(0.0, PART) * scale;
                let place = el().key(format!("part-{at}")).size(wide, high).a11y_hidden();
                match part.image.filter(|it| it.error().is_none()) {
                    Some(image) => place.pixels_fit(image.pixels(), SurfaceFit::Fill),
                    None => place,
                }
            });
            place.children(parts)
        }
        // As high as it will be, more or less, so that little moves once it is there.
        Page::Waiting => place.h(page.height as f32).clip_x().clip_y().child(mosaic(look)),
        Page::Failed => {
            let said = look.texts.page_unavailable.replacen("{}", &page.title, 1);
            let said = text(said).font(font::SMALL).color(look.theme.t.muted_foreground);
            place.h(80.0).center().child(said)
        }
    }
}

impl<S: 'static> Rows<'_, S> {
    pub(crate) fn page(&self, state: &S, id: ItemId, lane: f32) -> El {
        let Some(Item { kind: ItemKind::Page(it), .. }) = self.chat.item(id) else { return col() };
        let wide = (lane - 8.0).max(1.0);
        let shown = (self.access.page)(state, self.look, it, wide);
        let enlarge = matches!(shown, Page::Drawn { .. }).then(|| {
            let (enlarge, it) = (self.access.enlarge_page, it.clone());
            let button = Button::sign(&icons::MAXIMIZE_2, self.look.texts.open_full_screen);
            let button = button.kind(Kind::Glass).size(Size::Xs);
            let button = button.build(self.look, move |state: &mut S, _: &mut Tx| enlarge(state, it.clone()));
            row()
                .key("tools")
                .absolute(0.0, 8.0)
                .w_full()
                .px(8.0)
                .justify_end()
                .group_opacity(0.0, 1.0)
                .child(button)
        });
        let shown = page(self.look, it, shown, wide);
        col().hover_group().px(4.0).child(shown).children(enlarge)
    }
}
