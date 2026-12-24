//! Shows which line the search led to: it gets the keyboard and lights up.

use std::f32::consts::PI;
use std::time::Duration;

use crucible_kit::Look;
use crucible_proto::Time;
use rune::{El, Tx, el};

use crate::app::App;

/// How long it lights up, and how often.
const ONCE: Time = 650;
const TIMES: Time = 2;
const FRAME: Duration = Duration::from_millis(16);
const EDGE: f32 = 2.0;
const RADIUS: f32 = 12.0;

/// The line that was jumped to, until the keyboard goes elsewhere.
pub struct Jump {
    line: String,
    name: String,
    since: Time,
}

impl App {
    pub(super) fn jump_to(&mut self, line: String, name: String, tx: &mut Tx) {
        self.unfold_setting(&line);
        tx.scroll_into_view(line.clone());
        // It takes the keyboard only once it was jumped to. What it is looked for in is one key, no way.
        match (line.split('/').next(), line.rsplit_once('/')) {
            (Some(around), Some((_, key))) => tx.focus_when_shown_in(around, key, tx.focus_visible()),
            _ => tx.focus_when_shown(line.clone(), tx.focus_visible()),
        }
        self.jumped = Some(Jump { line, name, since: (self.clock)() });
    }

    pub fn keep_jump(&self, now: Time, tx: &mut Tx) -> bool {
        // One frame more takes the last of it away.
        let lights = self.jumped.as_ref().is_some_and(|it| now.saturating_sub(it.since) <= ONCE * TIMES + 50);
        if lights {
            tx.wake_after(FRAME);
        }
        lights
    }
}

/// How strong the light is after so many milliseconds.
fn strength(past: Time) -> f32 {
    if past >= ONCE * TIMES {
        return 0.0;
    }
    let turn = (past % ONCE) as f32 / ONCE as f32;
    (turn * PI).sin().powi(2)
}

/// The way through the children to a line, whose key names some of them from the outside in.
fn way(from: &El, keys: &[&str]) -> Option<Vec<usize>> {
    let (first, rest) = keys.split_first()?;
    from.children.iter().enumerate().find_map(|(at, it)| {
        let below = if it.key_ref() == Some(*first) { follow(it, rest) } else { None };
        let mut below = below.or_else(|| way(it, keys))?;
        below.insert(0, at);
        Some(below)
    })
}

fn follow(from: &El, keys: &[&str]) -> Option<Vec<usize>> {
    let Some((first, rest)) = keys.split_first() else { return Some(Vec::new()) };
    from.children.iter().enumerate().find_map(|(at, it)| {
        let mut below = (it.key_ref() == Some(*first)).then(|| follow(it, rest))??;
        below.insert(0, at);
        Some(below)
    })
}

/// Takes the line that `keys` lead to out of a page.
pub fn take(page: &mut El, line: &str) -> Option<El> {
    let way = way(page, &line.split('/').collect::<Vec<_>>())?;
    let line = way.into_iter().fold(page, |it, at| &mut it.children[at]);
    Some(std::mem::replace(line, el()))
}

/// Without motion there is only the ring of what has the keyboard.
pub fn light_up(app: &App, look: &Look, page: &mut El, calm: bool) {
    let Some(jump) = &app.jumped else { return };
    let keys: Vec<_> = jump.line.split('/').collect();
    let Some(way) = way(page, &keys) else { return };
    let line = way.into_iter().fold(page, |it, at| &mut it.children[at]);
    let taken = std::mem::replace(line, el());
    let taken = taken.focusable(true).chain_on_focus_change(|app: &mut App, on, _: &mut Tx| {
        if !on {
            app.jumped = None;
        }
    });
    // A button there says itself what it is.
    let taken =
        if keys.last() == Some(&"add") { taken } else { taken.role("group").label(jump.name.clone()) };
    *line = if calm {
        taken.focus_ring(EDGE, -EDGE, look.focus).focus_ring_radius(RADIUS)
    } else {
        let now = strength((app.clock)().saturating_sub(jump.since));
        let light = el()
            .key("light")
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .radius(RADIUS)
            .border(EDGE * now, look.theme.t.primary.alpha(0.7 * now))
            .a11y_hidden();
        taken.no_focus_ring().child(light)
    };
}

#[cfg(test)]
mod tests {
    use rune::col;

    use super::*;

    #[test]
    fn a_line_is_found_by_the_end_of_its_way() {
        let line = |key: &str| col().key(key.to_owned());
        let rows = |of: El| col().key("rows").child(of);
        let page = col()
            .child(line("one").child(rows(line("size"))))
            .child(col().child(line("two").child(line("head")).child(rows(line("size")))));
        assert_eq!(way(&page, &["two", "rows", "size"]), Some(vec![1, 0, 1, 0]));
        assert_eq!(way(&page, &["one"]), Some(vec![0]));
        assert_eq!(way(&page, &["one", "size"]), None);
    }

    #[test]
    fn it_lights_up_twice_and_is_gone() {
        let seen = [0, 325, 650, 975, 1300, 5000].map(|it| strength(it).round());
        assert_eq!(seen, [0.0, 1.0, 0.0, 1.0, 0.0, 0.0]);
    }
}
