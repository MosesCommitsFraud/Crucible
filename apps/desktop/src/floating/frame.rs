//! Where the floating browser stands above the chat and how large it is: it keeps the shape of the page, and out of
//! the way of the composer and of the infos. After DevBench, see THIRD_PARTY_NOTICES.md.

/// What it keeps away from the edges and from what it must not cover.
pub const GAP: f32 = 12.0;
/// It fits into a square of this side until the user makes it larger or smaller.
const USUAL: f32 = 320.0;
const LEAST: (f32, f32) = (240.0, 150.0);

pub type Size = (f32, f32);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// The chat around it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Room {
    pub size: Size,
    /// From where to where the composer goes, and how high it is.
    pub composer: Option<((f32, f32), f32)>,
    /// The same for the infos, and where they end below.
    pub infos: Option<((f32, f32), f32)>,
}

fn meets(a: (f32, f32), b: (f32, f32)) -> bool {
    a.0 < b.1 && a.1 > b.0
}

impl Room {
    fn floor(&self, span: (f32, f32)) -> f32 {
        let high = self.composer.filter(|it| meets(span, it.0)).map_or(0.0, |it| it.1);
        self.size.1 - high
    }

    fn ceiling(&self, span: (f32, f32)) -> f32 {
        self.infos.filter(|it| meets(span, it.0)).map_or(0.0, |it| it.1)
    }

    fn covers(&self, (x, y): (f32, f32), (width, height): Size) -> bool {
        let span = (x, x + width);
        y + height > self.floor(span) || y < self.ceiling(span)
    }

    fn inside(&self, (x, y): (f32, f32), (width, height): Size) -> (f32, f32) {
        let within = |at: f32, room: f32, own: f32| at.max(GAP).min((room - own - GAP).max(GAP));
        (within(x, self.size.0, width), within(y, self.size.1, height))
    }

    /// The nearest place to `at` that covers nothing.
    fn place(&self, at: (f32, f32), size: Size) -> (f32, f32) {
        let inside = self.inside(at, size);
        if !self.covers(inside, size) {
            return inside;
        }
        let up_or_down = |x: f32| {
            let span = (x, x + size.0);
            let y = inside.1.min(self.floor(span) - GAP - size.1).max(self.ceiling(span) + GAP).max(GAP);
            (x, y.min(self.size.1 - GAP - size.1))
        };
        let first = up_or_down(inside.0);
        let mut best =
            (first, if self.covers(first, size) { f32::INFINITY } else { (first.1 - inside.1).abs() });
        let span = (inside.0, inside.0 + size.0);
        let beside = [self.composer, self.infos].into_iter().flatten().filter(|it| meets(span, it.0));
        for x in beside.flat_map(|it| [it.0.0 - GAP - size.0, it.0.1 + GAP]) {
            let there = up_or_down(x);
            if self.inside(there, size).0 != x || self.covers(there, size) {
                continue;
            }
            let away = (x - inside.0).abs() + (there.1 - inside.1).abs();
            if away < best.1 {
                best = (there, away);
            }
        }
        best.0
    }
}

fn least(page: Size) -> f32 {
    LEAST.0.max(LEAST.1 * page.0 / page.1)
}

/// As wide as wanted, as far as there is room.
fn fit(wanted: f32, page: Size, most: Size, least: f32) -> Size {
    let shape = page.0 / page.1;
    let width = wanted.max(least).min(most.0.max(1.0)).min(most.1.max(1.0) * shape);
    (width.round(), (width / shape).round())
}

/// For a page this large. What the user chose stays, also where there is no room for it now.
pub fn frame(page: Size, room: &Room, width: Option<f32>, at: Option<(f32, f32)>) -> Frame {
    let wanted = width.unwrap_or(USUAL.min(USUAL * page.0 / page.1));
    let high = match (at, width) {
        (Some(at), Some(width)) => {
            let x = room.inside(at, (width, 0.0)).0;
            room.floor((x, x + width)) - room.ceiling((x, x + width))
        }
        _ => room.size.1 - room.composer.map_or(0.0, |it| it.1),
    };
    let most = (room.size.0 - 2.0 * GAP, high - 2.0 * GAP);
    let size = fit(wanted, page, most, width.unwrap_or(least(page)));
    let at = at.unwrap_or(match room.infos {
        Some(((_, right), bottom)) => (right - size.0, bottom + GAP),
        None => (room.size.0 - GAP - size.0, GAP),
    });
    let (x, y) = room.place(at, size);
    Frame { x, y, width: size.0, height: size.1 }
}

pub fn moved(start: Frame, by: (f32, f32), room: &Room) -> (f32, f32) {
    room.inside((start.x + by.0, start.y + by.1), (start.width, start.height))
}

/// Which way an edge or a corner goes: -1 is to the left or up, 1 to the right or down, 0 not at all.
pub type Way = (i8, i8);

/// After its edge or corner was dragged.
pub fn resized(start: Frame, way: Way, by: (f32, f32), page: Size, room: &Room) -> Frame {
    let (right, bottom) = (start.x + start.width, start.y + start.height);
    let span = (start.x, right);
    let (floor, ceiling) = (room.floor(span), room.ceiling(span));
    let most = (
        match way.0 {
            -1 => right - GAP,
            1 => room.size.0 - GAP - start.x,
            _ => room.size.0 - 2.0 * GAP,
        },
        match way.1 {
            -1 => bottom - ceiling - GAP,
            1 => floor - GAP - start.y,
            _ => floor - ceiling - 2.0 * GAP,
        },
    );
    let wide = start.width + f32::from(way.0) * by.0;
    let high = start.height + f32::from(way.1) * by.1;
    let shape = page.0 / page.1;
    // A corner follows the pointer along the diagonal of the shape.
    let wanted = match way {
        (0, _) => high * shape,
        (_, 0) => wide,
        _ => (wide + high / shape) / (1.0 + 1.0 / (shape * shape)),
    };
    let size = fit(wanted, page, most, start.width.min(least(page)));
    let at =
        (if way.0 < 0 { right - size.0 } else { start.x }, if way.1 < 0 { bottom - size.1 } else { start.y });
    let (x, y) = room.place(at, size);
    Frame { x, y, width: size.0, height: size.1 }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: Size = (1280.0, 800.0);

    fn room() -> Room {
        Room {
            size: (1000.0, 700.0),
            composer: Some(((150.0, 850.0), 130.0)),
            infos: Some(((708.0, 988.0), 200.0)),
        }
    }

    #[test]
    fn it_begins_at_the_top_right_or_below_the_infos() {
        let free = Room { size: (1000.0, 700.0), ..Room::default() };
        assert_eq!(frame(PAGE, &free, None, None), Frame { x: 668.0, y: 12.0, width: 320.0, height: 200.0 });
        assert_eq!(
            frame(PAGE, &room(), None, None),
            Frame { x: 668.0, y: 212.0, width: 320.0, height: 200.0 }
        );
        let phone = frame((390.0, 844.0), &free, None, None);
        assert_eq!((phone.width, phone.height), (240.0, 519.0));
    }

    #[test]
    fn it_keeps_off_the_composer_and_the_infos() {
        let low = frame(PAGE, &room(), None, Some((300.0, 650.0)));
        assert_eq!((low.x, low.y), (300.0, 358.0));
        let high = frame(PAGE, &room(), None, Some((500.0, 20.0)));
        assert_eq!((high.x, high.y), (376.0, 20.0), "beside the infos is nearer than below them");
        let narrow = Room { size: (300.0, 300.0), ..Room::default() };
        let small = frame(PAGE, &narrow, Some(800.0), None);
        assert_eq!((small.width, small.x), (276.0, 12.0));
    }

    #[test]
    fn an_edge_moves_and_the_opposite_one_stays() {
        let free = Room { size: (1000.0, 700.0), ..Room::default() };
        let start = Frame { x: 400.0, y: 300.0, width: 320.0, height: 200.0 };
        let left = resized(start, (-1, 0), (-80.0, 5.0), PAGE, &free);
        assert_eq!(left, Frame { x: 320.0, y: 300.0, width: 400.0, height: 250.0 });
        let corner = resized(start, (1, 1), (160.0, 100.0), PAGE, &free);
        assert_eq!(corner, Frame { width: 480.0, height: 300.0, ..start });
        let least = resized(start, (1, 0), (-300.0, 0.0), PAGE, &free);
        assert_eq!((least.width, least.height), (240.0, 150.0));
        assert_eq!(resized(start, (1, 0), (900.0, 0.0), PAGE, &free).width, 588.0);
        assert_eq!(moved(start, (-900.0, 10.0), &free), (12.0, 310.0));
    }
}
