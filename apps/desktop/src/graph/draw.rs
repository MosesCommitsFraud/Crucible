//! How the lines between commits look. Where they are is said by [`super::layout`].

use crucible_kit::{Look, spinner};
use crucible_theme::icons;
use rune::{Color, El, LineCap, Path, Shape, canvas_with, icon};

use crate::history::SIGN;

use super::layout::{Dot, Layout, Piece};

/// The colours of the branches, from the names of `crucible_theme::HUES`, one after another by their tone. Red, green
/// and amber mean how something went, so they are not among them, nor is teal, which is too close to green. The
/// first four are all different. Sky is like cyan and pink like fuchsia, so these stand apart, also where the row begins
/// anew, for which indigo is there twice.
const INKS: [&str; 6] = ["cyan", "pink", "indigo", "fuchsia", "sky", "indigo"];

/// How tall a row is, and how far apart the lanes are.
pub const ROW: f32 = 48.0;
pub const LANE: f32 = 14.0;
pub const LINE: f32 = 2.0;
const DOT: f32 = 4.0;
/// The line of what came in as one commit, which Git knows nothing of.
const FAINT: f32 = 0.45;

/// The colour of a line. The usual branch has the first tone and stays quiet.
pub fn ink(tone: usize, look: &Look) -> Color {
    match tone.checked_sub(1) {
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
pub fn row(pieces: Vec<Piece>, dot: Dot, it: Node, layout: &Layout, look: &Look) -> El {
    let of = |line: usize| ink(layout.lines[line].tone, look);
    // A line keeps its own colour where it turns into another.
    let colored = |piece: Piece| match piece {
        Piece::Up { line, .. } | Piece::Down { line, .. } | Piece::Leaves { line, .. } => (piece, of(line)),
        Piece::Joins { line, squashed: false, .. } => (piece, of(line)),
        Piece::Joins { line, .. } | Piece::Faint { line, .. } => (piece, faint(of(line))),
    };
    let pieces: Vec<(Piece, Color)> = pieces.into_iter().map(colored).collect();
    let (own, lanes) = (of(dot.line), layout.lanes);
    let x = |lane: usize| (lane as f32 + 0.5) * LANE;
    canvas_with(move |[_, tall], _| {
        let middle = tall / 2.0;
        let straight = |lane: usize, up: bool| {
            Path::new()
                .move_to([x(lane), if up { 0.0 } else { middle }])
                .line_to([x(lane), if up { middle } else { tall }])
        };
        let mut shape = Shape::new();
        for (piece, color) in &pieces {
            let path = match *piece {
                Piece::Up { lane, .. } => straight(lane, true),
                Piece::Down { lane, .. } => straight(lane, false),
                Piece::Faint { lane, up, .. } => straight(lane, up),
                Piece::Leaves { from, to, .. } => turn(x(from), x(to), middle, 0.0),
                Piece::Joins { from, to, .. } => turn(x(to), x(from), middle, tall),
            };
            shape = shape.stroke_path(&path, LINE, LineCap::Butt, *color);
        }
        node(shape, it, [x(dot.lane), middle], own)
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
