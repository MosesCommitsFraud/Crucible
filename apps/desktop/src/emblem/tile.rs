//! An icon that brings a box of its own does not lie on a tile, it becomes one. A box of one colour goes on to the
//! edge of the tile, and what is in it keeps its size. One with a gradient or a pattern would only look cut out in
//! front of any colour, so that the box itself is as large as the tile, as on the home screen of a phone.

use std::f32::consts::TAU;
use std::path::Path;

use rune::image::{ImageLimits, raster_rgba_contain, svg_rgba};

/// Sides in pixels. The icon takes as much of its tile as in the bar of projects.
const ICON: usize = 104;
pub const TILE: usize = 160;
/// No more of a picture is looked at.
const SOURCE: u32 = 512;

/// Around the box, and how far to the sides each colour is mixed with its neighbours.
const STEPS: usize = 256;
const MIXED: usize = 6;
/// How much the colours at the edge of a box may differ that counts as one of a single colour.
const ALIKE: f32 = 12.0;
/// So much of each side lies outside of the tile, and with it the line that many have around their box.
const TRIMMED: f32 = 0.035;

type Color = [f32; 3];
type Pixel = [f32; 4];

/// The pixels of the tile, unless the icon has no box.
pub fn read(path: &Path) -> Option<Vec<u8>> {
    let data = std::fs::read(path).ok()?;
    let drawn = path.extension().is_some_and(|it| it.eq_ignore_ascii_case("svg"));
    let (wide, high, pixels) = if drawn {
        svg_rgba(&data, SOURCE).ok()?
    } else {
        raster_rgba_contain(&data, SOURCE, SOURCE, ImageLimits::new()).ok()?
    };
    let source = Source { pixels: pixels.as_chunks().0, wide: wide as usize, high: high as usize };
    tile(&source)
}

struct Source<'a> {
    pixels: &'a [[u8; 4]],
    wide: usize,
    high: usize,
}

impl Source<'_> {
    /// Its colour times how much it covers, between the pixels as well.
    fn at(&self, x: f32, y: f32) -> Pixel {
        let own = |x: f32, y: f32| {
            let inside = (0.0..self.wide as f32).contains(&x) && (0.0..self.high as f32).contains(&y);
            let [r, g, b, a] = if inside {
                self.pixels[y as usize * self.wide + x as usize].map(f32::from)
            } else {
                [0.0; 4]
            };
            [r * a, g * a, b * a, a]
        };
        let (x, y) = (x - 0.5, y - 0.5);
        let (left, top) = (x.floor(), y.floor());
        let (right, below) = (x - left, y - top);
        let mut sum = [0.0; 4];
        for (dx, dy) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
            let share = (1.0 - (dx - right).abs()) * (1.0 - (dy - below).abs());
            for (sum, it) in sum.iter_mut().zip(own(left + dx, top + dy)) {
                *sum += it * share;
            }
        }
        sum
    }

    /// A square of it with `side` pixels. `from` and `span` are where it is when the whole is [`ICON`] wide.
    fn view(&self, from: [f32; 2], span: f32, side: usize) -> Vec<Pixel> {
        const NEAR: [f32; 3] = [1.0 / 6.0, 0.5, 5.0 / 6.0];
        let scale = self.wide.max(self.high).max(1) as f32 / ICON as f32;
        let to = |it: f32, from: f32, long: usize| {
            (from + it * span / side as f32 - ICON as f32 / 2.0) * scale + long as f32 / 2.0
        };
        let sampled = |at: usize| {
            let mut sum = [0.0; 4];
            for (dx, dy) in NEAR.into_iter().flat_map(|x| NEAR.map(|y| (x, y))) {
                let x = to((at % side) as f32 + dx, from[0], self.wide);
                let y = to((at / side) as f32 + dy, from[1], self.high);
                for (sum, it) in sum.iter_mut().zip(self.at(x, y)) {
                    *sum += it;
                }
            }
            let [r, g, b, a] = sum;
            let color = |it: f32| if a > 0.0 { it / a } else { 0.0 };
            [color(r), color(g), color(b), a / 9.0]
        };
        (0..side * side).map(sampled).collect()
    }
}

/// The part of the box that is sure to lie within its rounded corners and its edge.
struct Core {
    /// Of the shorter side of the whole box.
    side: f32,
    middle: [f32; 2],
    half: [f32; 2],
    radius: f32,
}

impl Core {
    fn of(icon: &[Pixel]) -> Option<Self> {
        let (mut from, mut to) = ([ICON; 2], [0; 2]);
        for (at, _) in icon.iter().enumerate().filter(|(_, it)| it[3] > 230.0) {
            for (axis, at) in [at % ICON, at / ICON].into_iter().enumerate() {
                (from[axis], to[axis]) = (from[axis].min(at), to[axis].max(at + 1));
            }
        }
        let sides = [0, 1].map(|it| to[it].saturating_sub(from[it]) as f32);
        let (short, long) = (sides[0].min(sides[1]), sides[0].max(sides[1]));
        let square = short >= ICON as f32 * 0.5 && long - short <= long * 0.12;
        square.then(|| Self {
            side: short,
            middle: [0, 1].map(|it| (from[it] + to[it]) as f32 / 2.0),
            half: sides.map(|it| it / 2.0 - short * 0.07),
            radius: short * 0.3,
        })
    }

    /// The place on its edge that is next to this one, and how far this one is outside.
    fn nearest(&self, place: [f32; 2]) -> ([f32; 2], f32) {
        let by = [0, 1].map(|it| place[it] - self.middle[it]);
        let flat = [0, 1].map(|it| {
            let most = self.half[it] - self.radius;
            by[it].clamp(-most, most)
        });
        let out = [by[0] - flat[0], by[1] - flat[1]];
        let far = out[0].hypot(out[1]);
        let share = if far > self.radius { self.radius / far } else { 1.0 };
        ([0, 1].map(|it| self.middle[it] + flat[it] + out[it] * share), (far - self.radius).max(0.0))
    }

    /// Which of the steps around the middle a place lies at.
    fn step(&self, place: [f32; 2]) -> usize {
        let angle = (place[1] - self.middle[1]).atan2(place[0] - self.middle[0]).rem_euclid(TAU);
        (angle / TAU * STEPS as f32) as usize % STEPS
    }
}

fn tile(source: &Source) -> Option<Vec<u8>> {
    let icon = source.view([0.0; 2], ICON as f32, ICON);
    let core = Core::of(&icon)?;
    // A sign with holes or with thin parts has no box, however much of the square it takes.
    let holes = icon.iter().enumerate().any(|(at, it)| {
        let place = [(at % ICON) as f32 + 0.5, (at / ICON) as f32 + 0.5];
        it[3] <= 230.0 && core.nearest(place).1 == 0.0
    });
    if holes {
        return None;
    }
    let edge = edge(&icon, &core);
    let usual = [0, 1, 2].map(|it| {
        let mut all: Vec<f32> = edge.iter().map(|color| color[it]).collect();
        all.sort_by(f32::total_cmp);
        all[STEPS / 2]
    });
    let other = |it: &&Color| (0..3).any(|at| (it[at] - usual[at]).abs() > ALIKE);
    if edge.iter().filter(other).count() * 32 < STEPS {
        // The box ends softly, and so does the line that many have around it.
        let from = (TILE - ICON) / 2;
        return Some(drawn(|x, y| {
            let place = [x, y].map(|it| it as f32 + 0.5 - from as f32);
            let within = (from..from + ICON).contains(&x) && (from..from + ICON).contains(&y);
            let own = if within { icon[(y - from) * ICON + x - from] } else { [0.0; 4] };
            (own, (1.0 - core.nearest(place).1 / 2.0).clamp(0.0, 1.0), usual)
        }));
    }
    let edge = mixed(&edge, MIXED);
    let span = core.side * (1.0 - 2.0 * TRIMMED);
    let from = core.middle.map(|it| it - span / 2.0);
    let own = source.view(from, span, TILE);
    // Its corners may be rounder than those of the tile. They go on in the colours next to them.
    Some(drawn(|x, y| {
        let place = [from[0] + x as f32 * span / TILE as f32, from[1] + y as f32 * span / TILE as f32];
        (own[y * TILE + x], 1.0, edge[core.step(core.nearest(place).0)])
    }))
}

/// Puts what a place has over the colour behind it, by how much it covers and by a share.
fn drawn(place: impl Fn(usize, usize) -> (Pixel, f32, Color)) -> Vec<u8> {
    let pixel = |at: usize| {
        let ([r, g, b, a], share, behind) = place(at % TILE, at / TILE);
        let share = a / 255.0 * share;
        let [r, g, b] = [(r, behind[0]), (g, behind[1]), (b, behind[2])]
            .map(|(own, behind)| (behind + (own - behind) * share).round() as u8);
        [r, g, b, 255]
    };
    (0..TILE * TILE).flat_map(pixel).collect()
}

/// The colours around the box, each as seen from its middle.
fn edge(icon: &[Pixel], core: &Core) -> Vec<Color> {
    let color = |step: usize| {
        let (y, x) = ((step as f32 + 0.5) / STEPS as f32 * TAU).sin_cos();
        let place = |reach: f32| [core.middle[0] + x * reach, core.middle[1] + y * reach];
        let mut reach = 0.0;
        while core.nearest(place(reach + 0.5)).1 == 0.0 {
            reach += 0.5;
        }
        let [x, y] = place(reach);
        let [r, g, b, _] = icon[y as usize * ICON + x as usize];
        [r, g, b]
    };
    (0..STEPS).map(color).collect()
}

/// Each with those next to it, once around.
fn mixed(edge: &[Color], by: usize) -> Vec<Color> {
    let mean = |at: usize, channel: usize| {
        let near = (0..=2 * by).map(|it| edge[(at + STEPS + it - by) % STEPS][channel]);
        near.sum::<f32>() / (2 * by + 1) as f32
    };
    (0..STEPS).map(|at| [0, 1, 2].map(|it| mean(at, it))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drawn_as(shape: &str) -> Option<Vec<u8>> {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("icon.svg");
        let svg = format!("<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 100 100'>{shape}</svg>");
        std::fs::write(&path, svg).unwrap();
        read(&path)
    }

    fn at(tile: &[u8], x: usize, y: usize) -> [u8; 4] {
        tile.as_chunks::<4>().0[y * TILE + x]
    }

    #[test]
    fn a_box_goes_on_to_the_edge_of_the_tile() {
        // The line around the box is gone as well.
        let shape = "<rect x='5' y='5' width='90' height='90' rx='20' fill='#204060' stroke='white'/>\
                     <circle cx='50' cy='50' r='20' fill='#ff0000'/>";
        let tile = drawn_as(shape).unwrap();
        for (x, y) in [(0, 0), (80, 2), (TILE - 1, 80), (80, 34), (38, 38)] {
            assert_eq!(at(&tile, x, y), [0x20, 0x40, 0x60, 255], "at {x}, {y}");
        }
        // Its size is the same: 20 of 100 are 21 of 104.
        assert_eq!(at(&tile, 80 + 19, 80), [255, 0, 0, 255]);
        assert_eq!(at(&tile, 80 + 23, 80), [0x20, 0x40, 0x60, 255]);
    }

    #[test]
    fn a_box_with_a_gradient_is_the_tile_itself() {
        let shape = "<linearGradient id='a' x2='0' y2='1'><stop stop-color='#fff'/><stop offset='1'/>\
                     </linearGradient><rect x='10' y='10' width='80' height='80' rx='30' fill='url(#a)'/>\
                     <rect x='30' y='30' width='40' height='40' fill='#ff0000'/>";
        let tile = drawn_as(shape).unwrap();
        let [top, middle, bottom] = [2, 80, TILE - 3].map(|y| at(&tile, 6, y)[0]);
        assert!(top > 180 && (100..156).contains(&middle) && bottom < 76, "{top} {middle} {bottom}");
        // Half of the box is red, so half of the tile is.
        assert_eq!([at(&tile, 42, 80), at(&tile, 118, 80)], [[255, 0, 0, 255]; 2]);
    }

    #[test]
    fn a_small_picture_fills_the_tile_too() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("favicon.png");
        image::RgbaImage::from_pixel(16, 16, image::Rgba([10, 200, 30, 255])).save(&path).unwrap();
        let tile = read(&path).unwrap();
        assert_eq!([at(&tile, 0, 0), at(&tile, 80, 80)], [[10, 200, 30, 255]; 2]);
    }

    #[test]
    fn a_sign_without_a_box_has_no_tile() {
        assert_eq!(drawn_as("<path d='M50 5 95 95H5z'/>"), None);
        assert_eq!(
            drawn_as("<circle cx='50' cy='50' r='35' fill='none' stroke='red' stroke-width='28'/>"),
            None
        );
        assert_eq!(drawn_as("<rect y='30' width='100' height='40'/>"), None);
    }
}
