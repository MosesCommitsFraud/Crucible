//! How the lines between commits look. Where they are is said by [`super::layout`].

use crucible_kit::{Look, spinner};
use crucible_theme::icons;
use rune::{Color, El, LineCap, Path, Shape, canvas_with, icon};

use crate::history::SIGN;

use super::layout::{Dot, Piece};

/// The colours of the branches, from the names of `crucible_theme::HUES`, one after another by their lane. Red, green
/// and amber mean how something went, so they are not among them.
const INKS: [&str; 6] = ["cyan", "pink", "indigo", "teal", "fuchsia", "sky"];

/// How tall a row is, and how far apart the lanes are.
pub const ROW: f32 = 48.0;
const LANE: f32 = 14.0;
const LINE: f32 = 2.0;
const DOT: f32 = 4.0;
/// The line of what came in as one commit, which Git knows nothing of.
const FAINT: f32 = 0.45;

/// The colour of what is in a lane. The usual branch is in the first and stays quiet.
pub fn ink(lane: usize, look: &Look) -> Color {
    match lane.checked_sub(1) {
        Some(at) => look.theme.hue(INKS[at % INKS.len()]),
        None => look.theme.muted,
    }
}

/// What a commit is in the graph.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Node {
    Commit,
    /// It brings lines together.
    Merge,
    /// It is checked out.
    Here,
}

fn node(shape: Shape, node: Node, at: [f32; 2], color: Color) -> Shape {
    let circle = |radius: f32| Path::arc(at, radius, 0.0, std::f32::consts::TAU).close();
    match node {
        Node::Commit => shape.fill_path(&circle(DOT), color),
        Node::Merge => shape.fill_path(&circle(DOT + 1.0), color),
        Node::Here => {
            shape.fill_path(&circle(DOT), color).stroke_path(&circle(DOT + 2.5), 1.5, LineCap::Round, color)
        }
    }
}

/// What goes on in a thread that works on a branch. Its title says the rest beside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Doing {
    Working,
    Resting,
}

pub fn doing(it: Doing, look: &Look) -> El {
    match it {
        Doing::Working => spinner(look, SIGN, look.theme.muted),
        Doing::Resting => icon(&icons::MESSAGE, SIGN).color(look.theme.muted).a11y_hidden(),
    }
}

/// The part of all lines that is in one row, with its commit.
pub fn row(pieces: Vec<Piece>, dot: Dot, it: Node, lanes: usize, look: &Look) -> El {
    let inks: Vec<Color> = (0..lanes).map(|it| ink(it, look)).collect();
    // A line keeps the colour of its own lane where it turns into another.
    let x = |lane: usize| (lane as f32 + 0.5) * LANE;
    canvas_with(move |[_, tall], _| {
        let middle = tall / 2.0;
        let straight = |lane: usize, up: bool| {
            Path::new()
                .move_to([x(lane), if up { 0.0 } else { middle }])
                .line_to([x(lane), if up { middle } else { tall }])
        };
        let mut shape = Shape::new();
        for piece in &pieces {
            let (path, color) = match *piece {
                Piece::Up { lane, .. } => (straight(lane, true), inks[lane]),
                Piece::Down { lane, .. } => (straight(lane, false), inks[lane]),
                Piece::Faint { lane, up, .. } => (straight(lane, up), faint(inks[lane])),
                Piece::Leaves { from, to, .. } => (turn(x(from), x(to), middle, 0.0), inks[to]),
                Piece::Joins { from, to, squashed, .. } => {
                    let color = if squashed { faint(inks[from]) } else { inks[from] };
                    (turn(x(to), x(from), middle, tall), color)
                }
            };
            shape = shape.stroke_path(&path, LINE, LineCap::Butt, color);
        }
        node(shape, it, [x(dot.lane), middle], inks[dot.lane])
    })
    .key("graph")
    .size(lanes as f32 * LANE, ROW)
    .a11y_hidden()
}

fn faint(color: Color) -> Color {
    color.alpha(color.a * FAINT)
}

/// From a commit at the height `middle` aside, and then into the lane that goes on to `edge`.
fn turn(from: f32, to: f32, middle: f32, edge: f32) -> Path {
    let half = f32::midpoint(middle, edge);
    Path::new().move_to([from, middle]).cubic_to([to, middle], [to, half], [to, edge])
}
