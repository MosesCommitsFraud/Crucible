//! Several threads are settled, brought back or woken in one go: the button of one is dragged over the others.

use crucible_kit::Look;
use crucible_proto::ThreadId;
use crucible_theme::{font, icons, size};
use rune::{DragPayload, El, PayloadHover, icon, row, text};

use crate::app::App;
use crate::overview::{self, Shelf};

/// What is dragged: the button of this thread.
struct Swept(ThreadId);

pub struct Sweep {
    from: ThreadId,
    to: ThreadId,
    /// Those between the two, in the order of the list.
    rows: Vec<ThreadId>,
    /// Outside of the list it does nothing.
    outside: bool,
}

impl App {
    /// The part of the list a thread stands in, if the button there can be pressed.
    fn swept_part(&self, thread: ThreadId) -> Option<(Shelf, bool)> {
        let found = self.state.threads.get(&thread)?;
        let shelf = overview::shelf(self, found);
        let works = shelf == Shelf::Active && self.state.active_turn(thread).is_some();
        (!works).then_some((shelf, found.pinned))
    }

    fn begin_sweep(&mut self, from: ThreadId) {
        self.list.sweep = Some(Sweep { from, to: from, rows: vec![from], outside: false });
    }

    fn sweep_over(&mut self, thread: Option<ThreadId>, inside: bool) {
        let Some(mut sweep) = self.list.sweep.take() else { return };
        sweep.outside = !inside;
        if let Some(to) = thread.filter(|it| inside && *it != sweep.to) {
            sweep.to = to;
            let part = self.swept_part(sweep.from);
            let listed = self.listed_rows();
            let place = |id| listed.iter().position(|it| *it == id);
            if let (Some(from), Some(to)) = (place(sweep.from), place(to)) {
                let between = listed[from.min(to)..=from.max(to)].iter().copied();
                sweep.rows = between.filter(|it| self.swept_part(*it) == part).collect();
            }
        }
        self.list.sweep = Some(sweep);
    }

    pub fn is_swept(&self, thread: ThreadId) -> bool {
        self.list.sweep.as_ref().is_some_and(|it| !it.outside && it.rows.contains(&thread))
    }

    fn end_sweep(&mut self) {
        let Some(sweep) = self.list.sweep.take() else { return };
        // Some may have begun to work meanwhile.
        let part = self.swept_part(sweep.from);
        let rows: Vec<_> = sweep.rows.into_iter().filter(|it| self.swept_part(*it) == part).collect();
        match part {
            Some((Shelf::Active, _)) => self.settle_all(rows),
            Some((Shelf::Snoozed, _)) => rows.into_iter().for_each(|it| self.wake_thread(it)),
            Some(_) => rows.into_iter().for_each(|it| self.settle(it, false)),
            None => {}
        }
    }
}

/// Lets the button of a thread be dragged over others.
pub fn starts(thread: ThreadId, button: El) -> El {
    button
        .drag_payload(Swept(thread))
        .drag_preview_opacity(0.0)
        .on_payload_drag_start(|app: &mut App, it: &DragPayload, _| {
            if let Some(Swept(from)) = it.downcast_ref() {
                app.begin_sweep(*from);
            }
        })
        .on_payload_drag_end(|app: &mut App, _, _| app.list.sweep = None)
}

/// A row over which it can be dragged, or the list around the rows.
pub fn takes(thread: Option<ThreadId>, element: El) -> El {
    element
        .accepts_payload(|_: &App, it: &DragPayload| it.is::<Swept>())
        .on_payload_hover(move |app: &mut App, it: &PayloadHover, _| app.sweep_over(thread, it.over()))
        .on_payload_drop(|app: &mut App, _: &DragPayload, _, _| app.end_sweep())
}

/// What will be done with a thread, at the end of its row.
pub fn badge(app: &App, thread: ThreadId, look: &Look) -> Option<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let (shelf, _) = app.swept_part(thread).filter(|_| app.is_swept(thread))?;
    let (glyph, said) = match shelf {
        Shelf::Active => (&icons::CIRCLE_CHECK, texts.settle),
        Shelf::Snoozed => (&icons::ALARM_CLOCK_OFF, texts.wake),
        Shelf::Settled | Shelf::Archived => (&icons::UNDO_2, texts.unsettle),
    };
    let badge = row()
        .key("swept")
        .h(20.0)
        .px(6.0)
        .gap(4.0)
        .center_y()
        .radius(size::SMALL_RADIUS)
        .fill(t.primary.alpha(0.1))
        .border(1.0, t.primary.alpha(0.4))
        .child(icon(glyph, 12.0).color(t.primary).a11y_hidden())
        .child(text(said).font(font::TINY_MEDIUM).color(t.primary));
    Some(badge)
}
