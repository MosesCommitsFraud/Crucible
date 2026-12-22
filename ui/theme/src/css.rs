//! A colour of a theme as it is written in a file: `#1f1f1f`, or any other way CSS writes a single colour.

use std::fmt::{Display, Formatter};
use std::str::FromStr;

use rune::Color;
use serde::{Deserialize, Serialize};

use crate::oklch::{Lch, Srgb};
use crate::palette::{Rgb, rgb};

/// Opaque, or a veil over whatever lies below, as some surfaces are.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Tone {
    pub rgb: Rgb,
    pub alpha: u8,
}

impl From<Rgb> for Tone {
    fn from(rgb: Rgb) -> Self {
        Self { rgb, alpha: u8::MAX }
    }
}

impl Tone {
    pub fn color(self) -> Color {
        self.rgb.color().alpha(f32::from(self.alpha) / 255.0)
    }

    /// The same the other way round.
    pub fn of(color: Color) -> Self {
        Self { rgb: Rgb::of(color.alpha(1.0)), alpha: (color.a.clamp(0.0, 1.0) * 255.0).round() as u8 }
    }

    /// As it is seen on `ground`.
    pub fn on(self, ground: Rgb) -> Rgb {
        self.seen(ground.into()).rounded()
    }

    pub(crate) fn seen(self, ground: Srgb) -> Srgb {
        ground.under(self.rgb.into(), f64::from(self.alpha) / 255.0)
    }
}

impl Display for Tone {
    fn fmt(&self, f: &mut Formatter) -> std::fmt::Result {
        write!(f, "{}", self.rgb)?;
        if self.alpha < u8::MAX { write!(f, "{:02x}", self.alpha) } else { Ok(()) }
    }
}

impl From<Tone> for String {
    fn from(tone: Tone) -> Self {
        tone.to_string()
    }
}

impl TryFrom<String> for Tone {
    type Error = String;

    fn try_from(code: String) -> Result<Self, String> {
        code.parse()
    }
}

impl FromStr for Tone {
    type Err = String;

    fn from_str(code: &str) -> Result<Self, String> {
        let code = code.trim().to_ascii_lowercase();
        let read = match code.strip_prefix('#') {
            Some(digits) => hex(digits),
            None => named(&code).or_else(|| function(&code)),
        };
        read.ok_or_else(|| format!("{code:?} is not a colour"))
    }
}

fn hex(digits: &str) -> Option<Tone> {
    if !digits.bytes().all(|it| it.is_ascii_hexdigit()) {
        return None;
    }
    let long: String = match digits.len() {
        3 | 4 => digits.chars().flat_map(|it| [it, it]).collect(),
        6 | 8 => digits.to_owned(),
        _ => return None,
    };
    let value = u32::from_str_radix(&long, 16).ok()?;
    Some(if long.len() == 8 {
        Tone { rgb: rgb(value >> 8), alpha: value as u8 }
    } else {
        Tone::from(rgb(value))
    })
}

fn named(name: &str) -> Option<Tone> {
    match name {
        "white" => Some(rgb(0xffffff).into()),
        "black" => Some(rgb(0x000000).into()),
        "transparent" => Some(Tone { rgb: rgb(0x000000), alpha: 0 }),
        _ => None,
    }
}

/// Such as `rgb(31 31 31 / 50%)`, `rgba(31, 31, 31, 0.5)` or `oklch(0.62 0.2 280)`.
fn function(code: &str) -> Option<Tone> {
    let (name, rest) = code.split_once('(')?;
    let inside = rest.strip_suffix(')')?;
    let (inside, alpha) = match inside.split_once('/') {
        Some((inside, alpha)) => (inside, Some(alpha.trim())),
        None => (inside, None),
    };
    let mut parts: Vec<&str> =
        inside.split(|it: char| it == ',' || it.is_whitespace()).filter(|it| !it.is_empty()).collect();
    // `color(display-p3 1 0.5 0)` names its space first.
    let space = (name.trim() == "color" && !parts.is_empty()).then(|| parts.remove(0));
    let alpha = alpha.or_else(|| (parts.len() == 4).then(|| parts.pop()).flatten());
    let alpha = alpha.map_or(Some(1.0), |it| part(it, 1.0))?.clamp(0.0, 1.0);
    let [a, b, c] = parts.try_into().ok()?;
    let color = match name.trim() {
        "rgb" | "rgba" => Srgb([part(a, 255.0)?, part(b, 255.0)?, part(c, 255.0)?]),
        "hsl" | "hsla" => hsl(degrees(a)?, hundredth(b)?, hundredth(c)?),
        "oklch" => Lch { l: part(a, 1.0)?.clamp(0.0, 1.0), c: part(b, 0.4)?.max(0.0), h: degrees(c)? }.rgb(),
        "oklab" => {
            let (a, b, l) = (part(b, 0.4)?, part(c, 0.4)?, part(a, 1.0)?);
            Lch { l: l.clamp(0.0, 1.0), c: a.hypot(b), h: b.atan2(a).to_degrees() }.rgb()
        }
        "color" => {
            let color = [part(a, 1.0)?, part(b, 1.0)?, part(c, 1.0)?];
            match space? {
                "srgb" => Srgb(color.map(|it| it * 255.0)),
                "display-p3" => Srgb::of_p3(color),
                _ => return None,
            }
        }
        _ => return None,
    };
    Some(Tone { rgb: color.rounded(), alpha: (alpha * 255.0).round() as u8 })
}

fn number(code: &str) -> Option<f64> {
    if code == "none" {
        return Some(0.0);
    }
    code.parse().ok().filter(|it: &f64| it.is_finite())
}

/// A number, or a share of `whole`.
fn part(code: &str, whole: f64) -> Option<f64> {
    match code.strip_suffix('%') {
        Some(it) => Some(number(it)? / 100.0 * whole),
        None => number(code),
    }
}

/// From 0 to 1, written from 0 to 100 with or without its sign.
fn hundredth(code: &str) -> Option<f64> {
    Some((number(code.strip_suffix('%').unwrap_or(code))? / 100.0).clamp(0.0, 1.0))
}

fn degrees(code: &str) -> Option<f64> {
    // The longer name first, since one ends like the other.
    let units = [("deg", 1.0), ("grad", 0.9), ("rad", 180.0 / std::f64::consts::PI), ("turn", 360.0)];
    match units.into_iter().find_map(|(unit, of)| Some((code.strip_suffix(unit)?, of))) {
        Some((it, of)) => Some(number(it)? * of),
        None => number(code),
    }
}

fn hsl(h: f64, s: f64, l: f64) -> Srgb {
    let strongest = s * l.min(1.0 - l);
    Srgb([0.0, 8.0, 4.0].map(|n| {
        let k = (n + h.rem_euclid(360.0) / 30.0) % 12.0;
        (l - strongest * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)) * 255.0
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_is_read_the_ways_css_writes_it() {
        for (code, want) in [
            ("#1F1f00", "#1f1f00"),
            ("#abc", "#aabbcc"),
            ("#abc8", "#aabbcc88"),
            ("#11223380", "#11223380"),
            ("#112233ff", "#112233"),
            ("rgb(17 34 51)", "#112233"),
            ("rgba(17, 34, 51, 0.5)", "#11223380"),
            ("rgb(100% 0% 0% / 25%)", "#ff000040"),
            ("hsl(210, 50%, 40%)", "#336699"),
            ("hsl(0.5turn 100 50)", "#00ffff"),
            ("oklch(0.627955 0.257704 29.234)", "#ff0000"),
            ("oklch(62.7955% none none)", "#888888"),
            ("oklab(0.627955 0.224863 0.125846)", "#ff0000"),
            ("color(srgb 0.2 0.4 60%)", "#336699"),
            ("color(display-p3 1 1 1 / 50%)", "#ffffff80"),
            ("color(display-p3 0.5 0.5 0.5)", "#808080"),
            ("color(display-p3 0.2 0.4 0.6)", "#1b689d"),
            ("  WHITE ", "#ffffff"),
            ("transparent", "#00000000"),
        ] {
            assert_eq!(code.parse::<Tone>().map(|it| it.to_string()).as_deref(), Ok(want), "{code}");
        }
    }

    #[test]
    fn anything_else_is_no_colour() {
        for code in
            ["", "#", "#12", "#12345", "#+1f1f1", "#äää", "red-ish", "rgb(1 2)", "rgb(1 2 3", "rgb(a b c)"]
                .into_iter()
                .chain(["var(--x)", "oklch(from red l c h)", "hsl(nan 1 1)", "1f1f1f"])
                .chain(["color()", "color(srgb 1 1)", "color(rec2020 1 1 1)"])
        {
            assert!(code.parse::<Tone>().is_err(), "{code}");
        }
    }

    #[test]
    fn a_colour_no_screen_can_show_keeps_its_hue() {
        let bright: Tone = "oklch(0.7 0.4 150)".parse().expect("a colour");
        let got = Srgb::from(bright.rgb).lch();
        assert!((got.h - 150.0).abs() < 1.0 && (got.l - 0.7).abs() < 0.01, "{got:?}");
    }
}
