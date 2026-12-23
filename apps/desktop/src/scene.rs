//! The picture behind the window, for a theme that has one.

use std::cell::RefCell;

use crucible_kit::Look;
use crucible_theme::scene::{Picture, Scene, place};
use rune::{El, ImageFilter, Pixels, el};

use crate::app::App;
use crate::themes::Choice;

/// A picture with what was read of it. One that cannot be read is not tried again.
type Read = (&'static Picture, Option<Pixels>);

/// Those that were read. None is before it is seen.
#[derive(Default)]
pub struct Scenes {
    /// Only the one behind the window, as they are large.
    whole: RefCell<Option<Read>>,
    small: RefCell<Vec<Read>>,
}

impl Scenes {
    fn whole(&self, picture: &'static Picture) -> Option<Pixels> {
        let mut whole = self.whole.borrow_mut();
        if whole.as_ref().is_none_or(|it| it.0 != picture) {
            *whole = Some((picture, read(picture.bytes)));
        }
        whole.as_ref()?.1.clone()
    }

    /// For a window in small.
    pub fn small(&self, picture: &'static Picture) -> Option<Pixels> {
        let mut small = self.small.borrow_mut();
        if let Some(it) = small.iter().find(|it| it.0 == picture) {
            return it.1.clone();
        }
        let pixels = read(picture.small);
        small.push((picture, pixels.clone()));
        pixels
    }
}

fn read(png: &[u8]) -> Option<Pixels> {
    let read = image::load_from_memory_with_format(png, image::ImageFormat::Png).ok()?.to_rgba8();
    let (wide, high) = read.dimensions();
    Some(Pixels::from_rgba(wide, high, read.into_raw()))
}

impl App {
    /// What the theme in use lays behind the window.
    pub fn scene(&self, dark: bool) -> Option<Scene> {
        match self.theme_of(dark) {
            Choice::Named(it) if it.has(dark) => Scene::of(it),
            _ => None,
        }
    }
}

/// `scale` is how many points of the screen there are to one of the window, which is this wide and high.
pub fn behind(app: &App, look: &Look, (wide, high): (f32, f32), scale: f32) -> Option<El> {
    let scene = look.theme.scene.as_ref()?;
    let pixels = app.scenes.whole(scene.picture)?;
    let picture = place(scene, (wide, high), scale).pixels(&pixels).image_filter(ImageFilter::Nearest);
    let over = el().key("scene-over").absolute(0.0, 0.0).size(wide, high).fill(scene.over);
    let whole = el().key("scene").absolute(0.0, 0.0).size(wide, high).clip_rounded(0.0).a11y_hidden();
    Some(whole.child(picture).child(over))
}
