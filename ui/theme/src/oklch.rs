//! The colour maths behind the themes a user makes: OKLCH, what a screen can show of it, and contrast. It is done the
//! way DevBench does it, down to the steps of its searches, so that the same colours give the same theme. See
//! THIRD_PARTY_NOTICES.md.

use crate::palette::Rgb;

/// Red, green and blue from 0 to 255 as a screen takes them, but not rounded.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Srgb(pub [f64; 3]);

/// Lightness from 0 to 1, chroma, and hue in degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Lch {
    pub l: f64,
    pub c: f64,
    pub h: f64,
}

/// Below this luminance white can be read better than black.
const MIDDLE: f64 = 0.179;

impl From<Rgb> for Srgb {
    fn from(rgb: Rgb) -> Self {
        Self(rgb.bytes().map(f64::from))
    }
}

impl Srgb {
    /// Parts from 0 to 1 of a screen with stronger colours, as near as this one comes to them.
    pub fn of_p3(color: [f64; 3]) -> Self {
        let [r, g, b] =
            color.map(|it| if it <= 0.04045 { it / 12.92 } else { ((it + 0.055) / 1.055).powf(2.4) });
        let linear = [
            1.2249401762805 * r - 0.2249401762805 * g,
            -0.042056961239 * r + 1.042056961239 * g,
            -0.0196375547643 * r - 0.0786360655012 * g + 1.0982736202656 * b,
        ];
        Self(linear.map(|it| {
            let it = it.clamp(0.0, 1.0);
            (if it <= 0.0031308 { it * 12.92 } else { 1.055 * it.powf(1.0 / 2.4) - 0.055 }) * 255.0
        }))
    }

    pub fn rounded(self) -> Rgb {
        Rgb::from(self.0.map(|it| it.clamp(0.0, 255.0).round() as u8))
    }

    /// `over` painted over this colour at `share`.
    pub fn under(self, over: Self, share: f64) -> Self {
        Self(std::array::from_fn(|at| self.0[at] + (over.0[at] - self.0[at]) * share))
    }

    fn luminance(self) -> f64 {
        let [r, g, b] = self.0.map(|it| {
            let it = it / 255.0;
            if it <= 0.03928 { it / 12.92 } else { ((it + 0.055) / 1.055).powf(2.4) }
        });
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    pub fn dark(self) -> bool {
        self.luminance() < MIDDLE
    }

    pub fn contrast(self, other: Self) -> f64 {
        let (a, b) = (self.luminance(), other.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    pub fn lch(self) -> Lch {
        let [r, g, b] = self.0.map(|it| {
            let it = it / 255.0;
            if it <= 0.04045 { it / 12.92 } else { ((it + 0.055) / 1.055).powf(2.4) }
        });
        let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
        let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
        let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
        let a = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s;
        let b = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s;
        Lch {
            l: 0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s,
            c: a.hypot(b),
            h: b.atan2(a).to_degrees(),
        }
    }
}

impl Lch {
    fn linear(self) -> [f64; 3] {
        let (sin, cos) = self.h.to_radians().sin_cos();
        let (a, b) = (self.c * cos, self.c * sin);
        let l = (self.l + 0.3963377774 * a + 0.2158037573 * b).powi(3);
        let m = (self.l - 0.1055613458 * a - 0.0638541728 * b).powi(3);
        let s = (self.l - 0.0894841775 * a - 1.291485548 * b).powi(3);
        [
            4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
            -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
            -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s,
        ]
    }

    /// The same with only as much chroma as a screen can show.
    fn shown(self) -> Self {
        const FINE: f64 = 0.000001;
        let fits =
            |c: f64| Self { c, ..self }.linear().into_iter().all(|it| (-0.0001..=1.0001).contains(&it));
        if fits(self.c) {
            return self;
        }
        let (mut low, mut high) = (0.0, self.c);
        let steps = (self.c.max(FINE).log2() - FINE.log2()).ceil().max(1.0) as u32;
        for _ in 0..steps {
            let middle = (low + high) / 2.0;
            if fits(middle) { low = middle } else { high = middle }
        }
        Self { c: low, ..self }
    }

    /// As a screen shows it, in its whole steps.
    pub fn rgb(self) -> Srgb {
        Srgb(self.shown().linear().map(|it| {
            let it = if it <= 0.0031308 { it * 12.92 } else { 1.055 * it.powf(1.0 / 2.4) - 0.055 };
            (it.clamp(0.0, 1.0) * 255.0).round()
        }))
    }

    /// As much lighter, or darker, as it takes to be told from `ground` by `least`. The hue stays.
    pub fn readable(self, ground: Srgb, least: f64, lighter: bool) -> Self {
        let enough = |l: f64| Self { l, ..self }.rgb().contrast(ground) >= least;
        if enough(self.l) {
            return self;
        }
        let (mut low, mut high) = if lighter { (self.l, 1.0) } else { (0.0, self.l) };
        for _ in 0..18 {
            let middle = (low + high) / 2.0;
            if enough(middle) == lighter { high = middle } else { low = middle }
        }
        Self { l: if lighter { high } else { low }, ..self }
    }
}
