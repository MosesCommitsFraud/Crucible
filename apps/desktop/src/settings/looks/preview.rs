//! Themes in small: a window and a ball in their colours. Their measures and how the ball is painted are those of
//! T3 Code, see THIRD_PARTY_NOTICES.md.

use crucible_kit::Look;
use crucible_theme::scene::Scene;
use crucible_theme::{Colors, Named, Rgb, Role};
use rune::{Color, El, Shadow, el, row};

use crate::app::App;
use crate::themes::Choice;

/// How high the small window for light or dark is.
pub const WINDOW: f32 = 140.0;
/// How large the ball is with its edge.
pub const BALL: f32 = 56.0;

/// The colours of a theme that show in small.
#[derive(Clone, Copy)]
pub struct Sample {
    sidebar: Color,
    canvas: Color,
    surface: Color,
    accent_surface: Color,
    accent: Color,
    message: Color,
    action: Color,
    /// What lies behind it.
    scene: Option<Scene>,
}

impl Sample {
    fn of(colors: &Colors) -> Self {
        let of = |role: Role| colors.get(role).color();
        Self {
            sidebar: of(Role::Sidebar),
            canvas: of(Role::Canvas),
            surface: of(Role::Surface),
            accent_surface: of(Role::AccentSurface),
            accent: of(Role::Accent),
            message: of(Role::MessageSurface),
            action: of(Role::MessageAction),
            scene: None,
        }
    }

    /// So small its veils would hardly show, so that they are stronger here.
    fn glass(scene: Scene, colors: &Colors) -> Self {
        let veil = |share: f32| Color::WHITE.alpha(share);
        Self {
            sidebar: scene.side.fill,
            surface: Color::BLACK.alpha(0.5),
            accent_surface: veil(0.24),
            message: veil(0.14),
            action: scene.sheen[2],
            scene: Some(scene),
            ..Self::of(colors)
        }
    }

    /// Crucible's own theme is almost without colour, so that it is shown in colours made for that.
    fn standard(dark: bool) -> Self {
        let of = |in_dark: u32, in_light: u32| Color::srgb(if dark { in_dark } else { in_light });
        Self {
            sidebar: of(0x0f0f10, 0xfafafa),
            canvas: of(0x0a0a0a, 0xfcfcfc),
            surface: of(0x121212, 0xffffff),
            accent_surface: of(0x27272a, 0xf4f4f5),
            accent: of(0x1c1c1f, 0xf4f4f5),
            message: of(0x27272a, 0xe4e4e7),
            action: of(0x8b9cff, 0x4f46e5),
            scene: None,
        }
    }
}

/// A theme in one version, if it has it.
pub fn sample(app: &App, choice: Choice, dark: bool) -> Option<Sample> {
    match choice {
        Choice::Named(Named::Crucible) => Some(Sample::standard(dark)),
        Choice::Named(it) if it.has(dark) => Some(Sample::glass(Scene::of(it)?, it.colors(dark))),
        it => app.themes.half(it, dark).map(Sample::of),
    }
}

/// The balls of a theme for a tile, light first.
pub fn small_balls(app: &App, choice: Choice, look: &Look) -> El {
    let balls = [false, true].into_iter().filter_map(|dark| Some((dark, sample(app, choice, dark)?)));
    let boxes = balls.map(|(dark, it)| shrunk(look, it, dark, 44.0, 0.75));
    row().min_h(48.0).gap(4.0).center().children(boxes)
}

/// The same for the end of a line.
pub fn tiny_balls(app: &App, choice: Choice, look: &Look) -> El {
    let balls = [false, true].into_iter().filter_map(|dark| Some((dark, sample(app, choice, dark)?)));
    let boxes = balls.map(|(dark, it)| shrunk(look, it, dark, 12.0, 12.0 / (BALL - 4.0)));
    row().gap(4.0).center_y().a11y_hidden().children(boxes)
}

/// A ball at a part of its size, in the middle of a square with sides of `side`.
pub fn shrunk(look: &Look, it: Sample, dark: bool, side: f32, share: f32) -> El {
    let from = (side - BALL) / 2.0;
    el().size(side, side).child(ball(look, it, dark).absolute(from, from).scale(share))
}

/// A small window of this size. With two samples each has one half of it.
pub fn window(app: &App, look: &Look, size: (f32, f32), samples: &[Sample]) -> El {
    let t = &look.theme.t;
    let (wide, high) = (size.0 - 2.0, size.1 - 2.0);
    let middle = wide / 2.0;
    let panes = samples.iter().enumerate().map(|(at, it)| {
        let (from, to) = match (samples.len(), at) {
            (1, _) => (0.0, wide),
            (_, 0) => (0.0, middle - 1.0),
            _ => (middle + 1.0, wide),
        };
        let whole = el().absolute(-from, 0.0).size(wide, high).children(parts(app, it, wide, high));
        el().key(format!("pane-{at}"))
            .absolute(from + 1.0, 1.0)
            .size(to - from, high)
            .clip_corners([0.0; 4])
            .child(whole)
    });
    row()
        .w_full()
        .h(size.1)
        .radius(8.0)
        .clip_rounded(8.0)
        .border(1.0, t.border.alpha(t.border.a * 0.6))
        .children(panes)
        .a11y_hidden()
}

/// What is in the small window, by shares of its size.
fn parts(app: &App, it: &Sample, wide: f32, high: f32) -> Vec<El> {
    let line = Color::srgb(0x7f7f7f).alpha(0.25);
    let place = |x: f32, y: f32, w: f32, h: f32| el().absolute(x * wide, y * high).size(w * wide, h * high);
    let entry = |y: f32, fill: Color, share: f32| {
        place(0.03, y, 0.16, 0.07).radius(5.0).fill(fill.alpha(fill.a * share))
    };
    let picture = it.scene.and_then(|scene| {
        let pixels = app.scenes.small(scene.picture)?;
        let [x, y, wide, high] = scene.picture.fills((wide, high));
        Some(el().absolute(x, y).size(wide, high).pixels(&pixels))
    });
    let veil = it.scene.map(|scene| scene.main.under(place(0.22, 0.0, 0.78, 1.0)));
    let composer = {
        let (w, h) = (0.68 * wide, 0.15 * high);
        let words = el().w((w - 8.0) * 0.34).h(h * 0.26).radius(h * 0.13).fill(line.alpha(0.175));
        let send = h * 0.58;
        place(0.26, 0.77, 0.68, 0.15)
            .radius(6.0)
            .fill(it.surface)
            .border(1.0, line)
            .child(words.absolute(4.0, h * 0.37))
            .child(
                match it.scene {
                    Some(scene) => scene.strong(el()),
                    None => el().fill(it.action),
                }
                .absolute(w - 4.0 - send, (h - send) / 2.0)
                .size(send, send)
                .radius(send / 2.0),
            )
    };
    let (w, h) = (0.2 * wide, 0.46 * high);
    let details = [Color::srgb(0x34d399), it.action, Color::srgb(0xfbbf24)].into_iter().enumerate();
    let details = details.flat_map(|(at, ink)| {
        let (top, tall, left) = ((0.1 + 0.3 * at as f32) * h, 0.2 * h, 0.11 * w);
        let (dot, bar) = (tall * 0.26, tall * 0.3);
        let sign = el().absolute(left, top + (tall - dot) / 2.0).size(dot, dot).radius(dot / 2.0);
        let words = el().absolute(left + dot + 4.0, top + (tall - bar) / 2.0).size(0.78 * w * 0.52, bar);
        [sign.fill(ink.alpha(0.55)), words.radius(bar / 2.0).fill(line)]
    });
    let shade = Shadow { y: 2.0, blur: 5.0, color: Color::BLACK.alpha(0.14), ..Shadow::default() };
    let mut all = vec![
        place(0.0, 0.0, 1.0, 1.0).fill(it.canvas),
        place(0.0, 0.0, 0.22, 1.0).fill(it.sidebar).border_sides([0.0, 1.0, 0.0, 0.0], line),
        place(0.03, 0.08, 0.16, 0.08).radius(5.5).fill(it.surface).border(1.0, line),
        entry(0.22, it.accent_surface, 1.0),
        entry(0.32, it.message, 0.7),
        entry(0.42, it.message, 0.5),
        place(0.48, 0.11, 0.24, 0.09).radius(6.2).fill(it.message),
        place(0.27, 0.28, 0.34, 0.05).radius(3.4).fill(line),
        place(0.27, 0.38, 0.26, 0.05).radius(3.4).fill(line),
        composer,
        place(0.75, 0.08, 0.2, 0.46)
            .radius(8.0)
            .fill(it.surface)
            .border(1.0, line)
            .box_shadow(shade)
            .children(details),
    ];
    // Above the ground and below all else.
    all.splice(1..1, picture.into_iter().chain(veil));
    all
}

/// A light on the ball: from where on it, how far it reaches, and how strong it is on the way. The steps already
/// hold the blur that lies over the whole ball.
struct Light {
    center: [f32; 2],
    reach: f32,
    steps: [f32; 16],
}

impl Light {
    fn on(&self, ball: El, ink: Color) -> El {
        ball.radial_gradient(self.center, self.reach, stops(&self.steps, ink))
    }
}

fn stops(steps: &[f32; 16], ink: Color) -> Vec<(f32, Color)> {
    steps.iter().enumerate().map(|(at, share)| (at as f32 / 15.0, ink.alpha(ink.a * share))).collect()
}

/// The lights of the accent and of the main action, for the dark and for the light version.
const ACCENT: [Light; 2] = [
    Light {
        center: [0.258, 0.808],
        reach: 43.8,
        steps: [
            0.908, 0.89, 0.847, 0.79, 0.727, 0.659, 0.581, 0.491, 0.395, 0.297, 0.2, 0.111, 0.045, 0.012,
            0.002, 0.0,
        ],
    },
    Light {
        center: [0.742, 0.192],
        reach: 43.8,
        steps: [
            0.932, 0.919, 0.887, 0.845, 0.798, 0.741, 0.666, 0.569, 0.459, 0.345, 0.232, 0.129, 0.052, 0.014,
            0.002, 0.0,
        ],
    },
];
const ACTION: [f32; 16] = [
    0.399, 0.389, 0.364, 0.331, 0.296, 0.26, 0.224, 0.187, 0.151, 0.114, 0.078, 0.044, 0.018, 0.005, 0.001,
    0.0,
];
/// How much of the ground shows at the edge of the ball, which the blur makes soft.
const RIM: [f32; 16] =
    [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.002, 0.011, 0.038, 0.107, 0.237];

/// A theme as a ball.
pub fn ball(look: &Look, it: Sample, dark: bool) -> El {
    /// Inside of the edge.
    const SIDE: f32 = BALL - 4.0;
    let t = &look.theme.t;
    let toward = Color::srgb(if dark { 0x09090b } else { 0xffffff });
    let ground = {
        let [from, to] = [it.canvas, toward].map(Color::to_oklab);
        Color::from_oklab(std::array::from_fn(|at| from[at] + (to[at] - from[at]) * 0.2))
    };
    let behind = Rgb::of(t.background).under(Rgb::of(t.card), 0.6).color();
    let (accent, center) = if dark { (&ACCENT[0], [0.852, 0.148]) } else { (&ACCENT[1], [0.148, 0.852]) };
    let action = Light { center, reach: 45.06, steps: ACTION };
    let round = || el().size(SIDE, SIDE).radius(SIDE / 2.0);
    let rim = round().radial_gradient([0.5, 0.5], SIDE / 2.0, stops(&RIM, behind));
    let ball = action.on(round().fill(ground), it.action).child(accent.on(round(), it.accent).child(rim));
    let shade = Color::BLACK.alpha(if dark { 0.18 } else { 0.08 });
    row()
        .size(BALL, BALL)
        .radius(BALL / 2.0)
        .border(2.0, t.background)
        .box_shadow(Shadow { y: 1.0, blur: 2.0, color: shade, ..Shadow::default() })
        .center()
        .child(ball)
        .a11y_hidden()
}
