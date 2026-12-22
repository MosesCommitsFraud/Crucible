//! Where everything on the map is, before it is moved or enlarged.

use rune::Path;

use super::Held;

/// The names of the columns, and what is below them.
const HEADING: f32 = 28.0;
const WINDOW: f32 = 44.0;
const PILL: f32 = 18.0;
/// Between two computers.
const GAP: f32 = 28.0;
/// A computer whose name takes one line, and one with two.
const CARD: (f32, f32) = (56.0, 68.0);
/// So long a name still takes one line on the narrowest card.
const ONE_LINE: usize = 13;
/// A small map is not enlarged further than this,
const LARGEST: f32 = 1.15;
/// and the place it is in gets no lower or higher than this.
const HEIGHT: (f32, f32) = (180.0, 840.0);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// How wide each part is, from left to right: the window, the line up to the name on it, that name, the rest of the
/// line and the computer.
#[derive(Clone, Copy)]
struct Widths([f32; 5]);

impl Widths {
    const NARROW: Self = Self([124.0, 28.0, 72.0, 14.0, 148.0]);
    const USUAL: Self = Self([136.0, 72.0, 82.0, 20.0, 164.0]);
    const ROOMY: Self = Self([148.0, 112.0, 88.0, 26.0, 180.0]);

    fn all(self) -> f32 {
        self.0.iter().sum()
    }

    /// As wide as `room` lets them be. The lines give up their room before anything gets smaller, and a map with
    /// much of it is enlarged first.
    fn within(room: f32) -> Self {
        let narrow = room < Self::USUAL.all();
        let wanted = if narrow { room } else { room / LARGEST };
        let end = if narrow { Self::NARROW } else { Self::ROOMY };
        if !narrow && wanted <= Self::USUAL.all() {
            return Self::USUAL;
        }
        let part = ((wanted - Self::USUAL.all()) / (end.all() - Self::USUAL.all())).clamp(0.0, 1.0);
        let mut widths = Self::USUAL.0;
        for (it, end) in widths.iter_mut().zip(end.0) {
            *it = (*it + (end - *it) * part).floor();
        }
        Self(widths)
    }
}

/// The line to one computer, and where the name on it is.
#[derive(Debug, PartialEq)]
pub struct Route {
    from: [f32; 2],
    to: [f32; 2],
    pub pill: Rect,
}

impl Route {
    /// A curve up to the name, and straight on from there.
    pub fn path(&self, at: [f32; 2], scale: f32) -> Path {
        let place = |x: f32, y: f32| [at[0] + x * scale, at[1] + y * scale];
        let ([x, y], [end, to]) = (self.from, self.to);
        let wide = self.pill.x - x;
        let reach = (wide * 0.6).min(24.0).max(wide / 2.0);
        Path::new()
            .move_to(place(x, y))
            .cubic_to(place(x + reach, y), place(self.pill.x - reach, to), place(self.pill.x, to))
            .line_to(place(end, to))
    }
}

/// Around the whole map.
fn padding(wide: f32) -> f32 {
    if wide < 720.0 { 16.0 } else { 28.0 }
}

pub struct Places {
    pub window: Rect,
    pub computers: Vec<Rect>,
    pub routes: Vec<Route>,
    wide: f32,
    high: f32,
}

impl Places {
    /// One computer below the other, and the window at the middle of them.
    pub fn new(names: &[String], room: f32) -> Self {
        // In steps, so that it does not move with every point while the window gets wider.
        let room = (room / 16.0).floor() * 16.0;
        let widths = Widths::within(room - 2.0 * padding(room));
        let [window, wire, pill, rest, card] = widths.0;
        let mut y = HEADING;
        let mut computers = Vec::with_capacity(names.len());
        for name in names {
            let h = if name.chars().count() > ONE_LINE { CARD.1 } else { CARD.0 };
            computers.push(Rect { x: window + wire + pill + rest, y, w: card, h });
            y += h + GAP;
        }
        let high = y - GAP;
        let middle = HEADING + (high - HEADING) / 2.0;
        let routes = computers.iter().map(|it| {
            let to = it.y + it.h / 2.0;
            let pill = Rect { x: window + wire, y: to - PILL / 2.0, w: pill, h: PILL };
            Route { from: [window, middle], to: [it.x, to], pill }
        });
        Self {
            window: Rect { x: 0.0, y: middle - WINDOW / 2.0, w: window, h: WINDOW },
            routes: routes.collect(),
            computers,
            wide: widths.all(),
            high,
        }
    }

    /// All of it in the middle of a place `wide` points wide, and how high that place is.
    pub fn fit(&self, wide: f32) -> (Held, f32) {
        let around = padding(wide);
        let across = ((wide - 2.0 * around) / self.wide).clamp(0.01, LARGEST);
        let high = (self.high * across + 2.0 * around).ceil().clamp(HEIGHT.0, HEIGHT.1);
        let scale = across.min((high - 2.0 * around) / self.high);
        (Held { at: [(wide - self.wide * scale) / 2.0, (high - self.high * scale) / 2.0], scale }, high)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(count: usize) -> Vec<String> {
        (0..count).map(|it| format!("box-{it}")).collect()
    }

    #[test]
    fn one_computer_stands_beside_the_window() {
        let places = Places::new(&names(1), 846.0);
        let (view, high) = places.fit(846.0);
        assert_eq!((view.scale, high), (LARGEST, 180.0));
        let [window, computer] = [places.window, places.computers[0]].map(|it| view.rect(it));
        assert!((window.x - 104.45).abs() < 0.1 && (window.y - 80.8).abs() < 0.1, "{window:?}");
        assert!((computer.x - 534.55).abs() < 0.1 && (computer.w - 207.0).abs() < 0.1, "{computer:?}");
        // Its line is straight.
        assert_eq!(places.routes[0].from[1], places.routes[0].to[1]);
    }

    #[test]
    fn many_computers_and_little_room_still_fit() {
        for (count, wide) in [(1, 430.0), (4, 564.0), (12, 846.0), (40, 300.0)] {
            let places = Places::new(&names(count), wide);
            let (view, high) = places.fit(wide);
            let last = view.rect(*places.computers.last().unwrap());
            assert!(last.x + last.w <= wide && last.y + last.h <= high, "{count} in {wide}: {last:?}");
            assert!(view.at[0] >= 0.0 && view.at[1] >= 0.0);
        }
    }
}
