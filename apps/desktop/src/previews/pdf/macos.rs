//! PDFs as macOS itself draws them.

use std::path::Path;

use rune::PdfPreview;

use super::Drawn;

pub const DRAWS: bool = true;

/// So large is the picture that only says how large the page is.
const SMALL: u32 = 64;
/// How long the long side of a page is taken to be, since the system is only asked for pictures.
const LONG: f32 = 792.0;

pub struct Document(PdfPreview);

impl Document {
    pub fn open(path: &Path) -> Option<Self> {
        PdfPreview::open(std::fs::read(path).ok()?.into()).ok().map(Self)
    }

    pub fn sizes(&self, most: usize) -> Vec<[f32; 2]> {
        let size = |at| {
            let small = self.0.rasterize(at, SMALL).ok()?;
            Some([small.width, small.height].map(|it| it.max(1) as f32 / SMALL as f32 * LONG))
        };
        (0..self.0.page_count().min(most)).map_while(size).collect()
    }

    pub fn draw(&self, at: usize, wide: u32) -> Option<Drawn> {
        let small = self.0.rasterize(at, SMALL).ok()?;
        let long = wide * small.width.max(small.height) / small.width.max(1);
        let page = self.0.rasterize(at, long.clamp(1, PdfPreview::MAX_EDGE_PX)).ok()?;
        Some(Drawn::Dots(page.width, page.height, page.rgba.to_vec()))
    }
}
