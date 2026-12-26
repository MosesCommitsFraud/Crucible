//! An image over the whole window: fitted or closer, and one that is still to be sent can be drawn on.

mod draw;
mod marks;
mod paint;
mod view;

use std::path::Path;

use crucible_proto::{Attachment, Failure, ItemKind, ThreadId};
use rune::Tx;

pub use draw::Drawing;
pub use paint::{Layer, paint};
pub use view::dialog;

use crate::app::App;
use crate::attach::is_image;

const CLOSEST: f32 = 8.0;

pub struct Enlarged {
    /// All of the same message.
    images: Vec<Attachment>,
    at: usize,
    /// They belong to the message being written.
    own: bool,
    pub zoom: f32,
    /// How far the closer image is moved, from its corner.
    moved: [f32; 2],
    /// The same when the pointer went down.
    from: [f32; 2],
    pub drawing: Option<Drawing>,
}

impl Enlarged {
    pub fn new(images: Vec<Attachment>, at: usize, own: bool) -> Self {
        Self { images, at, own, zoom: 1.0, moved: [0.0; 2], from: [0.0; 2], drawing: None }
    }

    pub fn image(&self) -> &Attachment {
        &self.images[self.at]
    }

    /// Keeps what is under `at` in its place. `fitted` is the size of the image, `room` that of what shows it.
    fn zoom_to(&mut self, zoom: f32, at: Option<[f32; 2]>, fitted: [f32; 2], room: [f32; 2]) {
        let next = zoom.clamp(1.0, CLOSEST);
        for side in 0..2 {
            let (before, after) =
                ((fitted[side] * self.zoom).min(room[side]), (fitted[side] * next).min(room[side]));
            let from = at.map_or(before / 2.0, |it| it[side]);
            // What shows it grows around its middle.
            let to = from + (after - before) / 2.0;
            self.moved[side] = (self.moved[side] + from) / self.zoom * next - to;
        }
        self.zoom = next;
        self.keep_in(fitted, room);
    }

    fn move_by(&mut self, by: [f32; 2], fitted: [f32; 2], room: [f32; 2]) {
        self.moved = [self.moved[0] + by[0], self.moved[1] + by[1]];
        self.keep_in(fitted, room);
    }

    fn keep_in(&mut self, fitted: [f32; 2], room: [f32; 2]) {
        for side in 0..2 {
            let over = (fitted[side] * self.zoom - room[side]).max(0.0);
            self.moved[side] = self.moved[side].clamp(0.0, over);
        }
    }

    /// Something drawn is not left behind.
    fn stays(&self) -> bool {
        self.drawing.as_ref().is_some_and(Drawing::begun)
    }

    fn step(&mut self, on: bool) {
        if self.images.len() > 1 && !self.stays() {
            let count = self.images.len();
            let at = (self.at + if on { 1 } else { count - 1 }) % count;
            *self = Self::new(std::mem::take(&mut self.images), at, self.own);
        }
    }
}

impl App {
    pub fn enlarge(&mut self, image: Attachment) {
        let same = |it: &Attachment| it.path == image.path;
        let own = self.attached().iter().any(same);
        let of_message = self.chat.items().iter().find_map(|it| match &it.kind {
            ItemKind::User { attachments, .. } if attachments.iter().any(same) => {
                Some(attachments.as_slice())
            }
            _ => None,
        });
        let all = if own { self.attached() } else { of_message.unwrap_or_default() };
        let mut images: Vec<_> = all.iter().filter(|it| it.image).cloned().collect();
        let at = images.iter().position(same).unwrap_or_else(|| {
            images = vec![image];
            0
        });
        self.enlarged = Some(Enlarged::new(images, at, own));
    }

    /// Escape leaves the drawing or the pointing first.
    fn close_enlarged(&mut self) {
        if self.stop_pointing() {
            return;
        }
        let Some(shown) = &mut self.enlarged else { return };
        match &mut shown.drawing {
            Some(drawing) => {
                if !drawing.saving && !drawing.leave_label() {
                    shown.drawing = None;
                }
            }
            None => self.enlarged = None,
        }
    }

    /// The daemon has taken an image that was drawn on, or not.
    pub fn drawn(&mut self, draft: Option<ThreadId>, over: &str, result: Result<Attachment, Failure>) {
        let shown = self.enlarged.as_mut().filter(|it| it.image().path == over);
        match result {
            Ok(image) => {
                if let Some(it) = shown {
                    let at = it.at;
                    it.images[at] = image.clone();
                    it.drawing = None;
                }
                let files = match self.attached_as(draft) {
                    Ok(draft) => self.attached.get_mut(&draft).map(|it| &mut it.files),
                    Err(other) => Some(&mut other.files),
                };
                if let Some(it) = files.and_then(|it| it.iter_mut().find(|it| it.path == over)) {
                    *it = image;
                }
                self.save();
            }
            Err(_) => {
                if let Some(drawing) = shown.and_then(|it| it.drawing.as_mut()) {
                    (drawing.saving, drawing.failed) = (false, true);
                }
            }
        }
    }

    fn attach_enlarged(&mut self, tx: &mut Tx) {
        let Some(it) = self.enlarged.take() else { return };
        let image = it.image().clone();
        // Agents get a kind of image that they do not take as any other file.
        let image = Attachment { image: is_image(Path::new(&image.path)), ..image };
        self.add(self.open, image);
        self.save();
        tx.focus_when_shown_in("composer", "input", false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_under_the_pointer_stays_there() {
        let image = Attachment { name: "a.png".into(), path: "a.png".into(), image: true };
        let mut it = Enlarged::new(vec![image], 0, false);
        let (fitted, room) = ([400.0, 300.0], [400.0, 300.0]);
        it.zoom_to(2.0, Some([100.0, 60.0]), fitted, room);
        assert_eq!((it.zoom, it.moved), (2.0, [100.0, 60.0]));
        it.move_by([-500.0, 1000.0], fitted, room);
        assert_eq!(it.moved, [0.0, 300.0]);
        it.zoom_to(0.1, None, fitted, room);
        assert_eq!((it.zoom, it.moved), (1.0, [0.0, 0.0]));
        // A small one has room to grow first.
        it.zoom_to(2.0, None, [100.0, 100.0], room);
        assert_eq!(it.moved, [0.0, 0.0]);
    }
}
