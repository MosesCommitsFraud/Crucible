//! A picture behind the window, and what lies between it and everything that is read. The measures are those of
//! Cloudbreaker. For where the pictures come from see THIRD_PARTY_NOTICES.md; `tools/scenes.py` draws them.

use rune::{BackdropBlur, Color, El, el};

use crate::Named;
use crate::builtin::Glass;
use crate::controls::clearer;

/// A picture that is drawn in few colours and coarse points. Each point covers whole points of the screen.
#[derive(Debug)]
pub struct Picture {
    /// As a PNG.
    pub bytes: &'static [u8],
    /// The same for a small window, smoothed.
    pub small: &'static [u8],
    pub wide: u32,
    pub high: u32,
}

/// Two are the same if they are the same file. Their points are not compared, as this is asked for every frame.
impl PartialEq for Picture {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self.bytes, other.bytes)
    }
}

/// So wide the picture is drawn at least, in points.
const LEAST: f32 = 1536.0;

impl Picture {
    /// Where the picture lies in a window of this size: `[x, y, wide, high]` in points. It covers all of the window,
    /// its middle is the middle of the window, and with `scale` points of the screen to one its points stay square
    /// and alike.
    pub fn covers(&self, window: (f32, f32), scale: f32) -> [f32; 4] {
        let (wide, high) = (self.wide as f32, self.high as f32);
        let needed = window.0.max(LEAST).max(window.1 * wide / high);
        let point = (needed * scale / wide - 0.01).ceil().max(1.0) / scale;
        let (wide, high) = (wide * point, high * point);
        let from = |window: f32, own: f32| ((window - own) / 2.0 * scale).round() / scale;
        [from(window.0, wide), from(window.1, high), wide, high]
    }

    /// The same for a window in small, in which its points do not count.
    pub fn fills(&self, window: (f32, f32)) -> [f32; 4] {
        let (wide, high) = (self.wide as f32, self.high as f32);
        let share = (window.0 / wide).max(window.1 / high);
        let (wide, high) = (wide * share, high * share);
        [(window.0 - wide) / 2.0, (window.1 - high) / 2.0, wide, high]
    }
}

/// What covers one large part of the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ground {
    pub fill: Color,
    /// How much it blurs what is behind it.
    blur: f32,
    /// Another colour that `fill` goes over into, from this share of the width on.
    into: Option<(f32, Color)>,
}

impl Ground {
    pub(crate) fn plain(fill: Color) -> Self {
        Self { fill, blur: 0.0, into: None }
    }

    /// The one of its colours that covers least.
    #[cfg(test)]
    pub(crate) fn lightest(self) -> Color {
        self.into.map_or(self.fill, |(_, into)| if into.a < self.fill.a { into } else { self.fill })
    }

    pub fn under(self, it: El) -> El {
        let it = match self.into {
            Some((from, into)) => {
                let stops = [(0.0, self.fill), (from, self.fill), (1.0, into)];
                it.linear_gradient(std::f32::consts::FRAC_PI_2, stops)
            }
            None => it.fill(self.fill),
        };
        if self.blur > 0.0 { it.backdrop_blur(BackdropBlur::new(self.blur).saturate(1.4)) } else { it }
    }
}

/// How the parts of the window lie on the picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scene {
    pub picture: &'static Picture,
    /// Over all of the picture.
    pub over: Color,
    pub rail: Ground,
    pub side: Ground,
    pub main: Ground,
    /// What stands in the place of the main part for a while, as clear as the side beside it.
    pub sheet: Ground,
    /// What is told apart from the main part by looking through frosted glass: a panel, the terminals.
    pub panel: Ground,
    pub composer: Color,
    /// What frosted glass is made of.
    glass: Color,
    /// The colours a strong button goes through, from its one corner to the other.
    pub sheen: [Color; 3],
}

/// How much frosted glass blurs.
pub(crate) const BLUR: f32 = 24.0;

impl Scene {
    pub fn of(it: Named) -> Option<Self> {
        let Glass { tint, picture, .. } = it.glass()?;
        let black = |share: f32| Color::BLACK.alpha(share);
        let (side, main, sheet) = match it {
            Named::Cloudbreaker => (
                Ground::plain(black(0.48)),
                Ground { into: Some((0.0, black(0.25))), ..Ground::plain(black(0.48)) },
                black(0.48),
            ),
            _ => (
                Ground { into: Some((0.75, black(0.08))), ..Ground::plain(black(0.44)) },
                Ground::plain(Color::TRANSPARENT),
                black(0.32),
            ),
        };
        let glass = Color::srgb(tint.ground);
        Some(Self {
            picture,
            over: black(0.55),
            rail: Ground::plain(black(0.62)),
            side,
            main,
            sheet: Ground::plain(sheet),
            panel: Ground { blur: BLUR, ..Ground::plain(glass.alpha(0.5)) },
            composer: Color::srgb(0x0a0a0a).alpha(0.72),
            glass,
            sheen: [tint.from, tint.accent, tint.to].map(Color::srgb),
        })
    }

    /// The ground of a strong button.
    pub fn strong(&self, it: El) -> El {
        let [from, middle, to] = self.sheen;
        it.linear_gradient(std::f32::consts::PI * 0.75, [(0.0, from), (0.5, middle), (1.0, to)])
    }

    /// With glass that covers `percent` of what is behind it by the measure of the settings.
    pub(crate) fn covering(self, percent: u16) -> Self {
        let share = clearer(f32::from(percent.min(100)) / 100.0);
        let blur = if percent >= 100 { 0.0 } else { BLUR };
        let panel = Ground { blur, ..Ground::plain(self.glass.alpha(share)) };
        Self { panel, composer: self.composer.alpha((share + 0.22).min(1.0)), ..self }
    }
}

/// The picture itself, below everything else in the window.
pub fn place(scene: &Scene, window: (f32, f32), scale: f32) -> El {
    let [x, y, wide, high] = scene.picture.covers(window, scale);
    el().key("scene-picture").absolute(x, y).size(wide, high).a11y_hidden()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_covers_every_window_and_its_points_stay_whole() {
        let picture = Named::Cloudbreaker.picture().unwrap();
        for window in [(640.0, 420.0), (1280.0, 820.0), (1920.0, 1080.0), (2560.0, 1440.0), (900.0, 1600.0)] {
            for scale in [1.0, 1.25, 1.5, 2.0] {
                let [x, y, wide, high] = picture.covers(window, scale);
                let point = wide * scale / picture.wide as f32;
                assert!((point - point.round()).abs() < 0.001, "{window:?} at {scale}: {point}");
                assert!((x * scale - (x * scale).round()).abs() < 0.01, "{window:?} at {scale}: {x}");
                assert!(x <= 0.0 && y <= 0.0, "{window:?} at {scale}");
                assert!(x + wide >= window.0 && y + high >= window.1, "{window:?} at {scale}");
                assert!(point <= (window.0.max(window.1 * 1.6).max(LEAST) * scale / 768.0) + 1.0);
            }
        }
        // As in the original on a screen with two points to one.
        assert_eq!(picture.covers((1280.0, 820.0), 2.0)[2], 1536.0);
    }
}
