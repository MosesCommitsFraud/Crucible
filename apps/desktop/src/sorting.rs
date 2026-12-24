//! Projects and threads are put in order by dragging them in the sidebar.
//!
//! Threads go by their last work unless they are pinned. So dragging one between pinned threads pins it there, and
//! dragging it onto another thread or the heading of its project lets go of it. In the folder of a project it is
//! pinned there, so only the threads of that take it. Where nothing is pinned yet, a line above them takes the first
//! one. On the folder of another project it is asked to move there. On the shelves below the list it is put away, and
//! from there it comes back on the folder of its project.

use crucible_kit::Look;
use crucible_proto::{ProjectId, Thread, ThreadId};
use crucible_theme::size;
use rune::{DragPayload, El, PayloadHover, PointerEvent, PointerPress, Tx, col, el};

use crate::app::App;
use crate::overview::{self, Grouping, Order, Shelf, shelf};
use crate::sidebar::Submenu;

/// What is being dragged, or where it would go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    Project(ProjectId),
    /// The heading of its folder.
    Top(ProjectId),
    /// Above the threads of its project, while nothing is pinned there.
    Pins,
    /// The heading of what was put away.
    Away(Shelf),
    Thread(ThreadId),
}

/// The row under the pointer, and whether the dragged one would go below it.
pub type Place = (Row, bool);

/// Puts `moved` next to `target`. `all` is the order as it is shown.
fn put<T: Copy + PartialEq>(all: &[T], moved: T, target: Option<T>, below: bool) -> Vec<T> {
    let mut order: Vec<T> = all.iter().copied().filter(|it| *it != moved).collect();
    let at = target.and_then(|target| order.iter().position(|it| *it == target));
    order.insert(at.map_or(0, |it| it + usize::from(below)), moved);
    order
}

impl App {
    /// The user's own order begins as the projects stand.
    pub fn order_projects(&mut self, order: Order) {
        if order == Order::Own && self.list.projects.is_empty() {
            self.list.projects = overview::projects(self).iter().map(|it| it.id).collect();
        }
        self.list.order = order;
    }

    /// Whether the row that is dragged now could go there.
    pub fn drags_to(&self, target: Row) -> bool {
        self.list.dragged.is_some_and(|moved| self.can_move(moved, target))
    }

    fn can_move(&self, moved: Row, target: Row) -> bool {
        let thread = |id: ThreadId| self.state.threads.get(&id).filter(|it| shelf(self, it) == Shelf::Active);
        let pinned = |it: &&Thread| it.pinned;
        match (moved, target) {
            (Row::Project(moved), Row::Project(target)) => moved != target,
            (Row::Thread(moved), Row::Pins) => thread(moved).is_some_and(|it| !it.pinned),
            (Row::Thread(moved), Row::Away(Shelf::Snoozed)) => {
                self.can_snooze(moved) && thread(moved).is_some()
            }
            (Row::Thread(moved), Row::Away(Shelf::Settled)) => {
                thread(moved).is_some() && self.state.active_turn(moved).is_none()
            }
            (Row::Thread(moved), Row::Top(project)) if self.was_put_away(moved, project) => true,
            (Row::Thread(moved), Row::Top(project)) => {
                let own = |it: &Thread| it.project.is_some_and(|it| self.is_same(it, project));
                thread(moved).is_some_and(|it| it.pinned && own(it))
                    || self.moves_to(moved, project).is_some()
            }
            (Row::Thread(moved), Row::Thread(target)) if moved != target => {
                let (Some(moved), Some(target)) = (thread(moved), thread(target)) else { return false };
                let near = match (moved.project, target.project) {
                    _ if overview::grouping(self) == Grouping::State => true,
                    (Some(one), Some(other)) => self.is_same(one, other),
                    (one, other) => one == other,
                };
                near && [moved, target].iter().any(pinned)
            }
            _ => false,
        }
    }

    /// Whether it was put away and belongs to this project.
    fn was_put_away(&self, thread: ThreadId, project: ProjectId) -> bool {
        let Some(it) = self.state.threads.get(&thread) else { return false };
        matches!(shelf(self, it), Shelf::Snoozed | Shelf::Settled)
            && it.project.is_some_and(|it| self.is_same(it, project))
    }

    fn move_row(&mut self, moved: Row, (target, below): Place, at: PointerPress) {
        if !self.can_move(moved, target) {
            return;
        }
        match (moved, target) {
            (Row::Thread(thread), Row::Away(Shelf::Snoozed)) => {
                // Until when is for the user to say.
                self.list.menu = Some((thread, at));
                self.list.submenu = Some(Submenu::Snooze);
                return;
            }
            (Row::Thread(thread), Row::Away(_)) => return self.settle(thread, true),
            (Row::Thread(thread), Row::Top(project)) if self.was_put_away(thread, project) => {
                let snoozed =
                    self.state.threads.get(&thread).map(|it| shelf(self, it)) == Some(Shelf::Snoozed);
                return if snoozed { self.wake_thread(thread) } else { self.settle(thread, false) };
            }
            _ => {}
        }
        if let (Row::Thread(thread), Row::Top(folder)) = (moved, target)
            && let Some(project) = self.moves_to(thread, folder)
        {
            return self.ask_to_relocate_to(thread, Some(project));
        }
        match (moved, target) {
            (Row::Project(moved), Row::Project(target)) => {
                let all: Vec<_> = overview::groups(self).iter().map(|it| it.id).collect();
                // Those that are one go together, also if they are apart one day.
                let order = put(&all, moved, Some(target), below).into_iter();
                self.list.projects = order.flat_map(|it| self.alike(it)).map(|it| it.id).collect();
                self.list.order = Order::Own;
            }
            (Row::Thread(moved), _) => {
                let (target, on) = match target {
                    Row::Thread(it) => (Some(it), self.state.threads.get(&it).is_some_and(|it| it.pinned)),
                    _ => (None, target == Row::Pins),
                };
                if on {
                    let all: Vec<_> = overview::pinned(self).iter().map(|it| it.id).collect();
                    self.list.pins = put(&all, moved, target, below);
                }
                if self.state.threads.get(&moved).is_some_and(|it| it.pinned != on) {
                    self.turn_pin(moved);
                }
            }
            _ => {}
        }
    }
}

/// Lets a row of the sidebar be dragged and take others, and shows where one would go.
pub fn sortable(app: &App, row: Row, element: El, look: &Look) -> El {
    let element = takes(app, row, element, look);
    let dragged = match row {
        // The heading takes the press, so it is what the whole project is dragged by.
        Row::Top(project) => Row::Project(project),
        Row::Project(_) | Row::Pins | Row::Away(_) => return element,
        Row::Thread(_) => row,
    };
    drags(dragged, element)
}

/// Lets a row be dragged away, also where it takes no others.
pub fn drags(row: Row, element: El) -> El {
    element
        .drag_payload(row)
        .on_payload_drag_start(move |app: &mut App, _, _| app.list.dragged = Some(row))
        .on_payload_drag_end(|app: &mut App, _, _| (app.list.dragged, app.list.over) = (None, None))
}

/// Lets a row take others that are dragged onto it, and shows where one would go.
pub fn takes(app: &App, row: Row, element: El, look: &Look) -> El {
    let below = move |point: PointerEvent| {
        !matches!(row, Row::Top(_) | Row::Pins | Row::Away(_)) && point.y > point.h / 2.0
    };
    let wants = move |app: &App, payload: &DragPayload| {
        payload.downcast_ref::<Row>().is_some_and(|it| app.can_move(*it, row))
    };
    let over = app.list.over.filter(|it| it.0 == row);
    let into = match (row, app.list.dragged) {
        (Row::Top(folder), Some(Row::Thread(thread))) => {
            app.moves_to(thread, folder).is_some() || app.was_put_away(thread, folder)
        }
        (Row::Away(_), _) => true,
        _ => false,
    };
    let around = over.filter(|_| into).map(|_| {
        let around = el().key("moves-here").absolute(0.0, 0.0).w_full().h_full().a11y_hidden();
        around.radius(size::CONTROL_RADIUS).border(1.0, look.theme.t.primary.alpha(0.7))
    });
    let line = over.filter(|_| !into).map(|(_, below)| {
        let below = below || matches!(row, Row::Top(_));
        let line = el().key("goes-here").h(2.0).radius(1.0).fill(look.theme.frame_text).a11y_hidden();
        let place = col().key("between").absolute(0.0, 0.0).w_full().h_full();
        let place = if below { place.justify_end() } else { place };
        place.child(line.w_full())
    });
    element
        .accepts_payload(wants)
        .on_payload_hover(move |app: &mut App, hover: &PayloadHover, _| match hover.point() {
            Some(point) if hover.over() => app.list.over = Some((row, below(point))),
            _ => _ = app.list.over.take_if(|it| it.0 == row),
        })
        .on_payload_drop(move |app: &mut App, payload: &DragPayload, point: PointerEvent, _: &mut Tx| {
            app.list.over = None;
            if let Some(moved) = payload.downcast_ref::<Row>() {
                app.move_row(*moved, (row, below(point)), point.window());
            }
        })
        .children(line)
        .children(around)
}

#[cfg(test)]
mod tests {
    use super::put;

    #[test]
    fn a_row_goes_next_to_another_one() {
        let all = [1, 2, 3];
        assert_eq!(put(&all, 3, Some(1), false), [3, 1, 2]);
        assert_eq!(put(&all, 1, Some(2), true), [2, 1, 3]);
        assert_eq!(put(&all, 9, Some(2), false), [1, 9, 2, 3]);
        assert_eq!(put(&all, 2, None, false), [2, 1, 3]);
    }
}
