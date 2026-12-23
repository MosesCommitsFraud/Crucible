//! A film over the whole screen.

use crucible_kit::{Look, split_path};
use rune::{Color, El, Tx};
use rune_kit::{Dialog, DialogMetrics};

use super::clip::{self, Clip, Whose};
use super::{Previews, What};
use crate::app::App;

pub struct Full {
    whose: Whose,
    /// The window already filled the screen, and stays that way.
    was: bool,
}

impl Previews {
    fn with<T>(&self, whose: &Whose, draw: impl FnOnce(&Clip, &str) -> T) -> Option<T> {
        match whose {
            // It was drawn in the conversation just before, and stays as long as it is drawn here.
            Whose::Talk(path) => {
                let mut talk = self.talk.borrow_mut();
                let it = talk.get_mut(path)?;
                it.1 = true;
                Some(draw(&it.0, path))
            }
            Whose::File => match self.shown.borrow().as_ref() {
                Some(super::Shown { path, what: What::Clip(clip), .. }) => {
                    Some(draw(clip, &path.to_string_lossy()))
                }
                _ => None,
            },
        }
    }
}

impl App {
    pub(super) fn turn_full(&mut self, whose: &Whose, tx: &mut Tx) {
        if self.previews.full.is_some() {
            return self.leave_full(tx);
        }
        let Some(clip) = self.previews.clip(whose) else { return };
        clip.full = true;
        let was = self.previews.fills.get();
        self.previews.full = Some(Full { whose: whose.clone(), was });
        tx.set_full_screen(true);
    }

    fn leave_full(&mut self, tx: &mut Tx) {
        let Some(full) = self.previews.full.take() else { return };
        if let Some(clip) = self.previews.clip(&full.whose) {
            clip.full = false;
        }
        if !full.was {
            tx.set_full_screen(false);
        }
    }

    /// Leaves the whole screen once its film is gone, such as with its file.
    pub(super) fn keep_full(&mut self, tx: &mut Tx) {
        let whose = self.previews.full.as_ref().map(|it| it.whose.clone());
        if whose.is_some_and(|it| self.previews.clip(&it).is_none_or(|it| !it.full)) {
            self.leave_full(tx);
        }
    }
}

pub fn dialog(app: &App, look: &Look, (wide, high): (f32, f32), layer: &mut Vec<El>) {
    let Some(full) = &app.previews.full else { return };
    let film = app.previews.with(&full.whose, |clip, path| {
        let name = split_path(path).1.to_owned();
        (clip::full(clip, &name, look, [wide, high]), name)
    });
    let Some((film, name)) = film else { return };
    let mut kit = look.theme.kit.clone();
    kit.elevation.overlay = Vec::new();
    kit.c.scrim = Color::BLACK;
    kit.metrics.dialog = Some(DialogMetrics {
        radius: 0.0,
        fill: Some(Color::BLACK),
        border_width: 0.0,
        ..DialogMetrics::kit(&kit)
    });
    Dialog::new("full-film", name)
        .layer_margin(0.0)
        .open(true)
        .width(wide)
        .height(high)
        .header(false)
        .on_close_tx(App::leave_full)
        .child(film)
        .build(&kit, layer);
}
