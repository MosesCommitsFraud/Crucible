//! Shows where a colour of the theme is used, and finds the colour of what the user points at. Rune says how
//! everything in the window was drawn, and the theme says which role such a colour comes from, so that nothing is
//! drawn a second time for it. Roles that have the same colour cannot be told apart this way.

use std::cell::Cell;
use std::time::Duration;

use crucible_kit::Look;
use crucible_proto::Time;
use crucible_theme::{Role, Tokens, font, size};
use rune::{Color, Cursor, El, ElementInfo, PointerEvent, Shadow, Tx, el, text};

use super::draft::{Draft, TWO};
use super::families::{Group, name};
use crate::app::App;

/// How often it looks again where a colour is used.
const AGAIN: Time = 250;
/// How far a frame stays from what it is about.
const AROUND: f32 = 5.0;
/// What is part of the editor, by the first word of its key.
const OWN: [&str; 2] = ["theme-", "mix-"];

/// Something in the window that is framed.
#[derive(Clone, Copy, PartialEq)]
struct Spot {
    rect: [f32; 4],
    radius: f32,
}

#[derive(Default)]
pub struct Inspect {
    /// The next press takes the colour of what it is on.
    pub picking: bool,
    /// What the pointer is on, with its colour.
    over: Option<(Spot, Role)>,
    spots: Vec<Spot>,
    /// The colour it looked for last, and when.
    looked: Option<(Role, Time)>,
    /// What the window was drawn with last.
    pub(super) drawn: Cell<Option<Tokens>>,
}

impl Inspect {
    /// How often the chosen colour is seen.
    pub fn uses(&self) -> usize {
        self.spots.len()
    }
}

/// Background, edge and writing.
fn painted(it: &ElementInfo) -> [Option<Color>; 3] {
    [it.effective_fill, it.border_color, it.text_color]
}

/// Whether it is seen and no part of the editor.
fn counts(it: &ElementInfo) -> bool {
    let own = |it: &str| OWN.iter().any(|own| it.starts_with(own));
    let [_, _, wide, high] = it.visible;
    !it.exiting && it.opacity > 0.0 && wide > 0.0 && high > 0.0 && !it.path.split('/').any(own)
}

/// Where the colour stands among all. A veil of one of them counts only where none is exactly the same.
fn places(color: Color, all: &[Color]) -> Vec<usize> {
    let near = |one: f32, other: f32| (one - other).abs() < 1e-4;
    let ink = |it: &Color| near(it.r, color.r) && near(it.g, color.g) && near(it.b, color.b) && it.a > 0.0;
    let of = |veiled: bool| {
        let fits = |it: &Color| ink(it) && (veiled || near(it.a, color.a));
        all.iter().enumerate().filter(|it| fits(it.1)).map(|it| it.0).collect::<Vec<_>>()
    };
    if color.a <= 0.0 {
        return Vec::new();
    }
    let same = of(false);
    if same.is_empty() { of(true) } else { same }
}

fn spot(it: &ElementInfo) -> Spot {
    let [x, y, wide, high] = it.visible;
    let rect = [x - AROUND, y - AROUND, wide + 2.0 * AROUND, high + 2.0 * AROUND];
    Spot { rect, radius: (it.radius + AROUND).clamp(7.0, 18.0) }
}

impl Draft {
    /// Which colours of the window follow from this one, as it can be set now.
    fn follows(&self, role: Role) -> Vec<bool> {
        let colors = self.colors.of(self.dark);
        let roles: Vec<Role> = if self.advanced {
            role.family().collect()
        } else {
            Role::ALL.into_iter().filter(|it| colors.get(*it) == colors.get(role)).collect()
        };
        Tokens::from_roles(colors, self.dark, &roles)
    }

    fn used(&self, role: Role, elements: &[ElementInfo]) -> Vec<Spot> {
        let Some(all) = self.inspect.drawn.get().map(|it| it.all()) else { return Vec::new() };
        let from = self.follows(role);
        let is = |it: Color| places(it, &all).into_iter().any(|at| from[at]);
        let used = elements.iter().filter(|it| counts(it) && painted(it).into_iter().flatten().any(is));
        let mut spots = Vec::new();
        for it in used.map(spot) {
            if !spots.contains(&it) {
                spots.push(it);
            }
        }
        spots
    }

    /// The colour of what is drawn there, or else of what that lies on.
    fn at_point(&self, (x, y): (f32, f32), elements: &[ElementInfo]) -> Option<(Spot, Role)> {
        let all = self.inspect.drawn.get()?.all();
        let roles = TWO.into_iter().chain(Group::ALL.into_iter().flat_map(|it| it.roles().iter().copied()));
        let colors = self.colors.of(self.dark);
        let from = |it: Role| Tokens::from_roles(colors, self.dark, &it.family().collect::<Vec<_>>());
        let roles: Vec<_> = roles.map(|it| (it, from(it))).collect();
        let role_of = |color: Color| {
            let places = places(color, &all);
            places.into_iter().find_map(|at| roles.iter().find(|it| it.1[at]).map(|it| it.0))
        };
        let within = |it: &ElementInfo| {
            let [left, top, wide, high] = it.visible;
            (left..left + wide).contains(&x) && (top..top + high).contains(&y)
        };
        let mut next = elements.iter().rposition(|it| counts(it) && within(it));
        while let Some(it) = next.map(|it| &elements[it]) {
            if let Some(role) = painted(it).into_iter().flatten().find_map(role_of) {
                return Some((spot(it), role));
            }
            next = it.parent;
        }
        None
    }
}

impl App {
    /// Shows where a colour is used, or no longer.
    pub fn show_uses(&mut self, role: Role) {
        if let Some(it) = &mut self.themes.draft {
            it.at = if it.at == Some(role) { None } else { Some(role) };
        }
    }

    /// Lets the user take a colour from the window. A second time that ends, and no colour is chosen.
    pub fn pick_from_window(&mut self) {
        let Some(it) = &mut self.themes.draft else { return };
        let picking = !it.inspect.picking;
        (it.inspect, it.mixing) = (Inspect { picking, ..Inspect::default() }, None);
        if !picking {
            it.at = None;
        }
    }

    fn look_at_point(&mut self, at: (f32, f32), elements: &[ElementInfo], tx: &mut Tx) {
        let Some(it) = &mut self.themes.draft else { return };
        let over = it.at_point(at, elements);
        if over == it.inspect.over {
            tx.live_only();
        }
        it.inspect.over = over;
    }

    fn take_from_window(&mut self, tx: &mut Tx) {
        let Some((_, role)) = self.themes.draft.as_mut().and_then(|it| it.inspect.over) else { return };
        if !TWO.contains(&role) {
            self.advance_draft(true);
        }
        let Some(it) = &mut self.themes.draft else { return };
        (it.inspect, it.at, it.filter) = (Inspect::default(), Some(role), Default::default());
        // The window has parts of its own with such a key, as its sidebar.
        tx.scroll_into_view(format!("{}/uses", role.name()));
    }

    /// Looks where the chosen colour is used, again and again, as the window changes.
    pub fn keep_uses(&mut self, now: Time, tx: &mut Tx) -> bool {
        let Some(draft) = &mut self.themes.draft else { return false };
        let Some(role) = draft.at.filter(|_| !draft.inspect.picking) else {
            draft.inspect.looked = None;
            return !std::mem::take(&mut draft.inspect.spots).is_empty();
        };
        let past = draft.inspect.looked.filter(|it| it.0 == role).map(|it| now.saturating_sub(it.1));
        if past.is_none_or(|it| it >= AGAIN) {
            draft.inspect.looked = Some((role, now));
            tx.read_elements(move |app: &mut App, elements, tx| {
                let Some(draft) = &mut app.themes.draft else { return };
                let spots = draft.used(role, elements);
                if spots == draft.inspect.spots {
                    tx.live_only();
                }
                draft.inspect.spots = spots;
            });
        }
        tx.wake_after(Duration::from_millis(AGAIN));
        false
    }
}

/// What lies over the window and below the editor: frames, and what catches the pointer while a colour is picked.
pub(super) fn over(draft: &Draft, look: &Look, layer: &mut Vec<El>) {
    draft.inspect.drawn.set(Some(look.theme.t));
    let ring = look.theme.t.ring;
    let frame = |it: &Spot, fill: f32, edge: f32| {
        let [x, y, wide, high] = it.rect;
        let frame = el().absolute(x, y).size(wide, high).radius(it.radius).fill(ring.alpha(fill));
        let shade = Shadow { blur: 18.0, color: ring.alpha(0.38), ..Shadow::default() };
        frame.border(edge, ring.mix(Color::WHITE, 0.28)).box_shadow(shade)
    };
    if draft.inspect.picking {
        let catches = el()
            .key("theme-pick")
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .cursor(Cursor::Crosshair)
            .a11y_hidden()
            .on_pointer_move_local(|_: &mut App, at: PointerEvent, tx: &mut Tx| {
                let at = (at.window_x, at.window_y);
                tx.read_elements(move |app: &mut App, elements, tx| app.look_at_point(at, elements, tx));
            })
            .on_press(|app: &mut App, tx: &mut Tx| app.take_from_window(tx));
        layer.push(catches);
        layer.extend(draft.inspect.over.as_ref().map(|(it, role)| {
            let t = &look.theme.t;
            let words = text(name(*role, look.texts)).font(font::TINY_MEDIUM).color(t.foreground).truncate();
            let words =
                el().key("name").px(7.0).py(3.0).radius(size::SMALL_RADIUS).fill(t.popover).child(words);
            // Above it, or below where there is no room.
            let beside = if it.rect[1] < 32.0 { it.rect[3] + 5.0 } else { -29.0 };
            let words = words.absolute(0.0, beside).h(24.0).center_y().border(1.0, t.border);
            frame(it, 0.07, 1.0).key("theme-pick-frame").child(words).a11y_hidden()
        }));
        return;
    }
    if !draft.inspect.spots.is_empty() {
        let spots = draft.inspect.spots.iter().map(|it| frame(it, 0.09, 2.0));
        layer.push(el().key("theme-uses").absolute(0.0, 0.0).children(spots).a11y_hidden());
    }
}
