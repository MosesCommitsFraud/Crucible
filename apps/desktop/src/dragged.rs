//! What a thread does that is dragged out of its place, from the list or from the palette: in the message that is
//! written it is named, and on the folder of another project it is asked to move there.

use crucible_kit::Look;
use crucible_proto::{NamedThread, ProjectId, ThreadId};
use crucible_theme::{font, icons, size};
use rune::{DragPayload, El, PayloadHover, Tx, icon, row, text};

use crate::app::App;
use crate::sorting::Row;

/// The longest title that hangs at the pointer.
const TITLE: f32 = 240.0;

impl App {
    /// How a message names a thread. An answer is given in plain words.
    pub fn thread_named(&self, thread: ThreadId) -> String {
        let title = self.state.threads.get(&thread).map_or("", |it| &it.title);
        let title = if title.is_empty() { self.spoken().new_thread } else { title }.to_owned();
        if self.question().is_some() { title } else { NamedThread { thread, title }.written() }
    }

    /// All that are marked go with one of them.
    fn goes_with(&self, thread: ThreadId) -> Vec<ThreadId> {
        if self.list.marks.has(thread) { self.marked() } else { vec![thread] }
    }

    /// Those a message can name. The open one is where it is written.
    fn namable(&self, dragged: &DragPayload) -> Vec<ThreadId> {
        let Some(Row::Thread(thread)) = dragged.downcast_ref() else { return Vec::new() };
        let mut threads = self.goes_with(*thread);
        threads.retain(|it| Some(*it) != self.open && self.state.threads.contains_key(it));
        threads
    }

    fn name_dragged(&mut self, dragged: &DragPayload, tx: &mut Tx) {
        let words: String = self.namable(dragged).into_iter().map(|it| self.thread_named(it) + " ").collect();
        if !words.is_empty() {
            self.add_to_draft(&words, tx);
            self.save();
        }
    }

    /// The project behind a folder that a thread could move to: another one on its own computer.
    pub fn moves_to(&self, thread: ThreadId, folder: ProjectId) -> Option<ProjectId> {
        let own = self.state.threads.get(&thread)?.project.is_some_and(|it| self.is_same(it, folder));
        if own || !self.can_relocate(thread) || self.goes_with(thread).len() > 1 {
            return None;
        }
        self.ways_out_for(thread).into_iter().map(|it| it.id).find(|it| self.is_same(*it, folder))
    }
}

/// The field for a message, which takes threads.
pub fn takes_threads(field: El) -> El {
    field
        .accepts_payload(|app: &App, it: &DragPayload| !app.namable(it).is_empty())
        .on_payload_hover(|app: &mut App, it: &PayloadHover, _| app.list.naming = it.over())
        .on_payload_drop(|app: &mut App, it: &DragPayload, _, tx: &mut Tx| {
            app.list.naming = false;
            app.name_dragged(it, tx);
        })
}

/// Lets a line of the palette be dragged out of it. The palette makes way, and only the title stays at the pointer.
pub fn out_of_palette(thread: ThreadId, title: String, line: El, look: &Look) -> El {
    let look = look.clone();
    line.drag_payload(Row::Thread(thread))
        .drag_threshold(6.0)
        .drag_preview(move |_: &App| {
            let t = &look.theme.t;
            row()
                .h(28.0)
                .px(10.0)
                .gap(6.0)
                .center_y()
                .radius(size::CONTROL_RADIUS)
                .fill(t.popover)
                .border(1.0, t.border)
                .child(icon(&icons::MESSAGE_SQUARE, 14.0).color(t.muted_foreground))
                .child(text(title.clone()).font(font::SMALL).color(t.foreground).truncate().max_w(TITLE))
        })
        .drag_preview_opacity(1.0)
        .on_payload_drag_start(move |app: &mut App, _, _| {
            app.palette = None;
            app.list.dragged = Some(Row::Thread(thread));
        })
        .on_payload_drag_end(|app: &mut App, _, _| (app.list.dragged, app.list.over) = (None, None))
}
