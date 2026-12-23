//! An image, as large as there is room for it or as the user wants it.

use crucible_kit::{Look, sign_toggle, split_path, zoom_button, zoom_scale, zoom_strip};
use crucible_theme::icons;
use rune::{Cursor, El, MagnifyEvent, PointerPress, ScrollPos, SurfaceFit, Tx, col, el, row};

use crate::view::Access;

/// What scrolls the image.
const SCROLLS: &str = "file-image";
/// Around the image.
const AROUND: f32 = 16.0;
/// How much larger one step makes it, and the least and the most there is.
const STEP: f32 = 1.25;
const RANGE: (f32, f32) = (0.05, 8.0);

/// How the open image is looked at.
#[derive(Debug, Default)]
pub(crate) struct Sight {
    /// As large as there is room for it without one.
    zoom: Option<f32>,
    /// What there is room for, once that is laid out.
    room: [f32; 2],
    /// How far it is scrolled.
    moved: [f32; 2],
}

impl Sight {
    /// No image is made larger than it is to fill the room.
    fn fit(&self, [width, height]: [f32; 2]) -> f32 {
        let [wide, high] = self.room.map(|it| (it - 2.0 * AROUND).max(1.0));
        if self.room[0] == 0.0 { 1.0 } else { (wide / width).min(high / height).min(1.0) }
    }

    fn scale(&self, size: [f32; 2]) -> f32 {
        self.zoom.unwrap_or_else(|| self.fit(size))
    }

    /// Another image begins as large as there is room for it.
    pub fn forget(&mut self) {
        self.zoom = None;
    }

    fn by(&mut self, factor: f32, size: [f32; 2]) {
        self.zoom = Some((self.scale(size) * factor).clamp(RANGE.0, RANGE.1));
    }

    /// By a pinch, or by Ctrl and the wheel. Gives how far it has to be scrolled for what is under the pointer to
    /// stay there. One that is already smaller than the least does not grow by making it smaller.
    fn pinch(&mut self, factor: f32, at: [f32; 2], size: [f32; 2]) -> Option<[f32; 2]> {
        let before = self.scale(size);
        if factor <= 0.0 || factor == 1.0 || (factor < 1.0 && before <= RANGE.0) {
            return None;
        }
        self.by(factor, size);
        let after = self.scale(size);
        Some([0, 1].map(|side| {
            let starts = |scale: f32| {
                let long = size[side] * scale;
                ((long + 2.0 * AROUND).max(self.room[side]) - long) / 2.0
            };
            let on = (at[side] + self.moved[side] - starts(before)) / before;
            (on * after + starts(after) - at[side]).max(0.0)
        }))
    }
}

pub(crate) fn picture<S: 'static>(
    state: &S,
    look: &Look,
    access: Access<S>,
    path: &str,
    version: &str,
) -> Option<El> {
    let image = (access.picture)(state, path, version).filter(|it| it.error().is_none())?;
    let (texts, write) = (look.texts, access.write);
    let sight = &(access.read)(state).sight;
    let size = image.intrinsic_size().filter(|it| it.iter().all(|it| *it > 0.0));
    let said = size.map_or_else(
        || texts.image_loading.to_owned(),
        |[width, height]| format!("{} × {}", texts.grouped(width as u64), texts.grouped(height as u64)),
    );
    let known = size.unwrap_or([1.0, 1.0]);
    let scale = sight.scale(known);
    let steps = move |factor: f32| move |state: &mut S, _: &mut _| write(state).sight.by(factor, known);
    let is = |zoom: Option<f32>| sight.zoom == zoom;
    let to = |zoom: Option<f32>| move |state: &mut S| write(state).sight.zoom = zoom;
    let there = size.is_some();
    let buttons = vec![
        zoom_button(look, "out", &icons::MINUS, texts.zoom_out, there && scale > RANGE.0, steps(1.0 / STEP)),
        zoom_scale(look, &format!("{}%", (scale * 100.0).round()), 40.0),
        zoom_button(look, "in", &icons::PLUS, texts.zoom_in, there && scale < RANGE.1, steps(STEP)),
        sign_toggle(look, &icons::SCAN, texts.image_fit, is(None), to(None)).key("fit"),
        sign_toggle(look, &icons::MAXIMIZE, texts.image_actual, is(Some(1.0)), to(Some(1.0))).key("actual"),
    ];
    let [width, height] = known.map(|it| (it * scale).max(1.0));
    let (whole, name) = (path.to_owned(), split_path(path).1);
    let shown = el()
        .key("picture")
        .size(width, height)
        .cursor(Cursor::ZoomIn)
        .focusable(true)
        .focus_ring(2.0, 2.0, look.focus)
        .role("button")
        .label(texts.image_zoom.replacen("{}", name, 1))
        .pixels_fit(image.pixels(), SurfaceFit::Fit)
        .on_press(move |state: &mut S| (access.enlarge)(state, &whole));
    let shown = match access.offer_picture {
        Some(offer) => {
            let path = path.to_owned();
            shown.on_secondary_press(move |state: &mut S, at: PointerPress, _: &mut Tx| {
                offer(state, &path, at)
            })
        }
        None => shown,
    };
    let shown = there.then_some(shown);
    // At least as large as the room, so that a small one stands in its middle.
    let [least_wide, least_high] = sight.room;
    let page = row()
        .key("around")
        .min_w((width + 2.0 * AROUND).max(least_wide))
        .min_h((height + 2.0 * AROUND).max(least_high))
        .center()
        .children(shown);
    let view = col()
        .key(SCROLLS)
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll_xy()
        .on_layout(move |state: &mut S, [_, _, wide, high]| write(state).sight.room = [wide, high])
        .on_scroll_offset_state(move |state: &mut S, at: ScrollPos, tx: &mut Tx| {
            write(state).sight.moved = at.offset;
            tx.live_only();
        })
        .on_magnify(move |state: &mut S, pinch: MagnifyEvent, tx: &mut Tx| {
            let sight = &mut write(state).sight;
            let moved = if there { sight.pinch(1.0 + pinch.delta, [pinch.x, pinch.y], known) } else { None };
            if let Some([x, y]) = moved {
                // More of these can come before the next frame.
                sight.moved = [x, y];
                tx.scroll_to_instant(SCROLLS, x, y);
            }
            there
        })
        .child(page);
    Some(
        col()
            .key("image-view")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .child(zoom_strip(look, &said, buttons))
            .child(view),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_image_fits_its_room_and_no_small_one_grows() {
        let mut sight = Sight { room: [432.0, 232.0], ..Sight::default() };
        assert_eq!(sight.scale([800.0, 400.0]), 0.5);
        assert_eq!(sight.scale([100.0, 50.0]), 1.0);
        sight.by(STEP, [800.0, 400.0]);
        assert_eq!(sight.zoom, Some(0.625));
        sight.by(100.0, [800.0, 400.0]);
        assert_eq!(sight.zoom, Some(8.0));
    }

    #[test]
    fn a_pinch_keeps_what_is_under_it() {
        let mut sight = Sight { room: [432.0, 232.0], ..Sight::default() };
        let size = [800.0, 400.0];
        // Half as large, its corner is 16 from that of the room, and this is 100 and 50 into it.
        assert_eq!(sight.pinch(2.0, [116.0, 66.0], size), Some([100.0, 50.0]));
        sight.moved = [100.0, 50.0];
        assert_eq!(sight.pinch(0.5, [116.0, 66.0], size), Some([0.0, 0.0]));
        let mut small = Sight { room: [432.0, 232.0], ..Sight::default() };
        assert_eq!(small.pinch(0.5, [9.0, 9.0], [80000.0, 400.0]), None);
        assert_eq!(small.zoom, None);
    }
}
