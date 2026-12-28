//! The bar at the very left: the projects as places one goes between, and at its foot the ways to what is about all
//! of them. It is there with the list and without it.

use std::collections::HashMap;

use crucible_kit::{Look, raised};
use crucible_proto::{Project, ProjectId, ThreadId};
use crucible_theme::{icons, size};
use rune::{Color, Cursor, El, Icon, LoopSpec, ScrollSpec, Shadow, Tx, col, el, icon, row};

use super::foot;
use crate::app::App;
use crate::emblem::{self, emblem};
use crate::others::Thing;
use crate::overview::{self, Shelf, Status};
use crate::sorting::{Row, drags, takes};

/// The picture of a project on its tile, and its letters, which take all of it.
const PICTURE: f32 = 26.0;
const LETTERS: f32 = 34.0;
/// The sign of a state, how far its middle lies within the corner of a tile, and how much room is cut out around it.
const SIGN: f32 = 15.0;
const INSIDE: f32 = 3.5;
const CUT: f32 = 9.5;
/// Between two tiles, and between one and the line above the projects.
const GAP: f32 = 8.0;
/// What the list of projects keeps free at its ends, so that nothing of a tile is cut off there.
const ENDS: f32 = 6.0;
/// How strong the colour of letters is on a tile, at rest, under the pointer and when it is chosen.
const TINT: [f32; 3] = [0.17, 0.27, 0.34];

/// How much of the window it takes.
pub fn width(app: &App) -> f32 {
    if app.settings.rail && !crate::start::shown(app) { size::RAIL } else { 0.0 }
}

/// `lights` is what the window's own buttons take at the left.
pub fn rail(app: &App, look: &Look, lights: f32, layer: &mut Vec<El>) -> Option<El> {
    if width(app) == 0.0 {
        return None;
    }
    let (t, texts) = (&look.theme.t, look.texts);
    let scoped = app.scoped();
    let sign = icon(&icons::CRUCIBLE, PICTURE).color(t.sidebar_foreground).a11y_hidden();
    let sign = if scoped.is_empty() { sign } else { sign.group_opacity(0.6, 1.0) };
    // The mark stands for itself, without a tile around it.
    let home = tile(look, texts.all_projects, scoped.is_empty(), Face::Bare, sign, None, None)
        .key("home")
        .on_press(|app: &mut App| app.go_in_rail(None));
    // The window's own buttons stand there on macOS.
    let (above, below) = if lights > 0.0 { (None, Some(home)) } else { (Some(home), None) };
    let states = states(app);
    let projects = app.in_rail().into_iter().map(|project| {
        let signs = states.get(&project.id).copied().unwrap_or_default();
        place(app, project, scoped.contains(&project.id), signs, look)
    });
    let add = icon(&icons::PLUS, 18.0).color(super::quiet(look)).group_color(t.sidebar_foreground);
    let add = tile(look, texts.add_project, false, Face::Plain, add.a11y_hidden(), None, None)
        .key("add-project")
        .on_press(|app: &mut App, tx: &mut Tx| app.add_project_from(tx));
    let line =
        el().key("line").size(24.0, 1.0).fill(t.sidebar_foreground.alpha(t.sidebar_foreground.a * 0.18));
    let head = look.bar.max(size::HEADER);
    // The gap above it begins where the mark ends, as that has no tile one could see.
    let free = (if lights > 0.0 { size::RAIL_TILE } else { head } - PICTURE) / 2.0;
    let rule = row().key("rule").w_full().justify_center().mt(GAP - free).pb(GAP - ENDS).child(line);
    let active = match scoped.as_slice() {
        [one] => one.to_string(),
        _ => String::new(),
    };
    let column = col()
        .key("places")
        .grow(1.0)
        .h_full()
        .items_center()
        .child(row().key("head").w_full().h(head).center().window_drag().children(above))
        .children(below)
        .child(rule)
        .child(
            col()
                .key("projects")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .py(ENDS)
                .gap(GAP)
                .items_center()
                .scroll(ScrollSpec::default())
                .role("list")
                .label(texts.projects)
                // One stop for Tab, at the project that is chosen. The arrows go on from there.
                .focus_group()
                .focus_group_active(active)
                .children(projects)
                .child(add),
        )
        .child(foot::beside(app, look, layer));
    let edge = el().key("edge").w(1.0).h_full().fill(t.sidebar_border);
    Some(look.theme.rail.under(row().key("rail").w(size::RAIL).h_full()).child(column).child(edge))
}

/// A project as a place one can go to.
fn place(app: &App, project: &Project, chosen: bool, signs: Signs, look: &Look) -> El {
    let id = project.id;
    let mut label = app.title_of(project);
    let works = signs.works.then_some(look.texts.works);
    let state = signs.state.and_then(|it| super::state::sign(it, true, false, look));
    for said in state.map(|(_, said, _)| said).into_iter().chain(works) {
        label = format!("{label}, {said}");
    }
    if let Some(machine) = app.place_of(Thing::Project(id)).filter(|_| app.places_of(id).len() == 1) {
        label = format!("{label} · {machine}");
    }
    // Its own picture lies on the tile unless it can be one, and its letters take the whole of it.
    let (face, sign) = match emblem::letters_of(app, project, look) {
        Some((letters, color)) => {
            // On its own colour as strong as that the letters would be hard to read.
            let ink = if chosen { look.theme.t.sidebar_foreground } else { color };
            (Face::Tinted(color), emblem::written(letters, ink, LETTERS))
        }
        None => match emblem::tile(app, project) {
            Some(tile) => (Face::Filled, tile),
            None => (Face::Plain, emblem(app, project, look, PICTURE)),
        },
    };
    let badge = state.map(|(sign, _, color)| badge(sign, color));
    let around = signs.works.then(|| light(badge.is_some(), look));
    let tile = tile(look, &label, chosen, face, sign, around, badge)
        .key(id.to_string())
        .on_press(move |app: &mut App| app.go_in_rail(Some(id)))
        .on_secondary_press(move |app: &mut App, at, _| app.list.project_menu = Some((id, at)));
    drags(Row::Project(id), takes(app, Row::Project(id), tile, look))
}

/// What lies below the sign of a tile.
enum Face {
    /// Nothing. The sign is enough.
    Bare,
    Plain,
    /// Nothing either, as the picture takes the whole tile.
    Filled,
    /// The colour of a project that has only letters.
    Tinted(Color),
}

/// The chosen one stands out and has a bar at the edge of the window. `around` lies behind it, `badge` at its corner.
fn tile(
    look: &Look,
    label: &str,
    chosen: bool,
    below: Face,
    sign: El,
    around: Option<El>,
    badge: Option<El>,
) -> El {
    let t = &look.theme.t;
    let side = size::RAIL_TILE;
    let bar = el()
        .key("bar")
        .absolute(0.0, (side - 20.0) / 2.0)
        .size(3.0, 20.0)
        .corners([0.0, 2.0, 2.0, 0.0])
        .fill(t.sidebar_foreground)
        .a11y_hidden();
    // The ring of the keyboard lies around the face, not around the row, which is as wide as the bar of projects.
    let face = row().key("tile-face").size(side, side).center().radius(size::RAIL_RADIUS).child(sign);
    let face = match (chosen, below) {
        (_, Face::Bare) => face,
        // It answers the mouse with a shine, and its edge keeps it apart from a bar of the same colour.
        (_, Face::Filled) => {
            let shine = el().key("shine").absolute(0.0, 0.0).size(side, side).radius(size::RAIL_RADIUS);
            let shine = shine.border(1.0, t.foreground.alpha(if chosen { 0.28 } else { 0.12 })).a11y_hidden();
            let shine = shine.fill(t.foreground.alpha(0.0)).group_fill(t.foreground.alpha(0.08));
            let face = face.child(shine);
            if chosen { lifted(face) } else { face }
        }
        (true, Face::Plain) => lifted(raised(look, face).fill(t.row_active)),
        (true, Face::Tinted(tint)) => lifted(face.fill(tint.alpha(TINT[2])).border(1.0, tint.alpha(TINT[2]))),
        (false, Face::Plain) => face.fill(t.row_hover).group_fill(t.row_active),
        (false, Face::Tinted(tint)) => face.fill(tint.alpha(TINT[0])).group_fill(tint.alpha(TINT[1])),
    };
    // What is behind the bar shows between the two, also a picture.
    let face = if badge.is_some() {
        face.cutout_circle([side - INSIDE, INSIDE], CUT - 0.5, CUT + 0.5)
    } else {
        face
    };
    row()
        .w_full()
        .h(side)
        .justify_center()
        .hover_group()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(label.to_owned())
        .help(label.to_owned())
        .a11y_selected(chosen)
        .focusable(true)
        .focus_ring(2.0, -2.0, look.focus)
        .children(chosen.then_some(bar))
        .children(around)
        .child(face)
        .children(badge)
}

fn lifted(face: El) -> El {
    face.box_shadow(Shadow { y: 2.0, blur: 6.0, color: Color::BLACK.alpha(0.18), ..Shadow::default() })
}

/// How much a state says about a whole project: what needs the user first, then what failed, and then news.
fn weight(status: Status) -> u8 {
    match status {
        Status::Permission => 5,
        Status::Question => 4,
        Status::Plan => 3,
        Status::Limited => 2,
        Status::Failed => 1,
        Status::Working(_) | Status::Idle(_) => 0,
    }
}

/// What a tile says of its project.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Signs {
    pub works: bool,
    /// The weightiest state of its threads besides that. One where nothing happens has news.
    pub state: Option<Status>,
}

/// Those of every project that has some, by the first of those that are one with it.
pub fn states(app: &App) -> HashMap<ProjectId, Signs> {
    let mut states: HashMap<_, Signs> = HashMap::new();
    for thread in app.state.threads.values() {
        let Some(project) = thread.project else { continue };
        if overview::shelf(app, thread) != Shelf::Active || app.is_side_chat(thread) {
            continue;
        }
        let status = overview::status(app, thread);
        let works = matches!(status, Status::Working(_));
        let state = (!works && (weight(status) > 0 || thread.unread)).then_some(status);
        if works || state.is_some() {
            let known = states.entry(app.first_of(project)).or_default();
            let state = known.state.into_iter().chain(state).max_by_key(|it| weight(*it));
            *known = Signs { works: known.works || works, state };
        }
    }
    states
}

/// The state at the corner of a tile, with the sign that the threads in the list have for it.
fn badge(sign: &'static Icon, color: Color) -> El {
    let end = (size::RAIL - 1.0 + size::RAIL_TILE) / 2.0;
    row()
        .key("badge")
        .absolute(end - INSIDE - SIGN / 2.0, INSIDE - SIGN / 2.0)
        .size(SIGN, SIGN)
        .child(icon(sign, SIGN).key("sign").color(color))
        .a11y_hidden()
}

/// A light that runs around the tile while an agent works there. It rests where it is under reduced motion.
fn light(cut: bool, look: &Look) -> El {
    const WIDE: f32 = 2.0;
    const APART: f32 = 1.0;
    /// In how many steps the tail fades, and how much of the way it is long.
    const PIECES: usize = 20;
    const TAIL: f32 = 0.6;
    /// How many seconds it takes for the way.
    const AROUND: f64 = 2.2;
    let color = look.theme.t.info_foreground;
    let around = |by: f32| {
        let side = size::RAIL_TILE + 2.0 * by;
        el().absolute((size::RAIL - 1.0 - side) / 2.0, -by).size(side, side).radius(size::RAIL_RADIUS + by)
    };
    // Pieces of an edge, as nothing may lie below the tile: it would hide the picture of a theme. Each is shorter than
    // the one below it, and all end where the light is. So its tail fades, and it is as fast around the corners.
    let edge = |alpha: f32| around(WIDE + APART).border(WIDE, color.alpha(color.a * alpha));
    let straight = size::RAIL_TILE - 2.0 * size::RAIL_RADIUS;
    let whole = 4.0 * straight + std::f32::consts::TAU * (size::RAIL_RADIUS + APART + WIDE / 2.0);
    let bright = |piece: usize| (piece as f32 / PIECES as f32).powf(1.6) * 0.96;
    let pieces = (1..=PIECES).map(|it| {
        let long = whole * TAIL * (PIECES + 1 - it) as f32 / PIECES as f32;
        // What it adds to those below it.
        let adds = 1.0 - (1.0 - bright(it)) / (1.0 - bright(it - 1));
        let piece = edge(adds).key(format!("ring-{it}")).border_dash(long, whole - long);
        piece.looping(LoopSpec::dash_phase(AROUND))
    });
    let light = el().key("works").absolute(0.0, 0.0).size(size::RAIL - 1.0, size::RAIL_TILE).a11y_hidden();
    // The pattern of an edge runs against the clock, so all of it is seen in a mirror.
    let tail =
        el().key("tail").absolute(0.0, 0.0).size(size::RAIL - 1.0, size::RAIL_TILE).scale_xy(-1.0, 1.0);
    let light = light.child(edge(0.16).key("way")).child(tail.children(pieces));
    let corner = [(size::RAIL - 1.0 + size::RAIL_TILE) / 2.0 - INSIDE, INSIDE];
    if cut { light.cutout_circle(corner, CUT - 0.5, CUT + 0.5) } else { light }
}

impl App {
    /// The projects of the bar, the pinned ones first.
    fn in_rail(&self) -> Vec<&Project> {
        let mut all = overview::offered(self);
        all.retain(|it| self.lists_project(it.id));
        all
    }

    /// The one project that is chosen in the bar. The list shows only its threads then, without its name above them.
    pub fn railed(&self) -> Option<ProjectId> {
        match self.scoped().as_slice() {
            [one] if self.settings.rail => Some(*one),
            _ => None,
        }
    }

    /// Goes to a project of the bar, or to all of them. The list stays hidden if it is.
    pub fn go_in_rail(&mut self, project: Option<ProjectId>) {
        let Some(project) = project else {
            self.page = None;
            return self.limit_to(Vec::new());
        };
        let shown = self.sidebar;
        self.show_project(project);
        self.sidebar = shown;
    }

    /// The next place of the bar, or the one before. All projects stand above the first.
    pub fn step_in_rail(&mut self, down: bool, tx: &mut Tx) {
        let projects = self.in_rail().into_iter().map(|it| Some(it.id));
        let all: Vec<_> = std::iter::once(None).chain(projects).collect();
        let here = self.railed();
        let at = all.iter().position(|it| *it == here).unwrap_or(0);
        let next = all[(at + if down { 1 } else { all.len() - 1 }) % all.len()];
        self.go_in_rail(next);
        if let Some(project) = next {
            tx.scroll_into_view_in("rail", project.to_string());
        }
    }

    /// Whoever opens something of another project than the chosen one is there afterwards.
    pub fn follow_in_rail(&mut self, project: Option<ProjectId>) {
        self.follow_area(project);
        let Some(chosen) = self.railed() else { return };
        match project {
            Some(it) if self.is_same(it, chosen) => {}
            Some(it) => self.limit_to(vec![self.first_of(it)]),
            None => self.limit_to(Vec::new()),
        }
    }

    pub fn follow_thread_in_rail(&mut self, thread: ThreadId) {
        if let Some(project) = self.state.threads.get(&thread).map(|it| it.project) {
            self.follow_in_rail(project);
        }
    }
}
