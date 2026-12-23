//! The picture behind the window, for a theme that has one.

use std::cell::OnceCell;

use crucible_kit::Look;
use crucible_theme::scene::{Picture, Scene, place};
use rune::{El, ImageFilter, Pixels, el};

use crate::app::App;
use crate::themes::Choice;

/// Those that were read. None is before it is seen.
#[derive(Default)]
pub struct Scenes(OnceCell<Option<Pixels>>);

impl Scenes {
    fn pixels(&self, picture: &Picture) -> Option<&Pixels> {
        self.0.get_or_init(|| read(picture)).as_ref()
    }
}

fn read(picture: &Picture) -> Option<Pixels> {
    let read = image::load_from_memory_with_format(picture.bytes, image::ImageFormat::Png).ok()?.to_rgba8();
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
    let pixels = app.scenes.pixels(scene.picture)?;
    let picture = place(scene, (wide, high), scale).pixels(pixels).image_filter(ImageFilter::Nearest);
    let over = el().key("scene-over").absolute(0.0, 0.0).size(wide, high).fill(scene.over);
    let whole = el().key("scene").absolute(0.0, 0.0).size(wide, high).clip_rounded(0.0).a11y_hidden();
    Some(whole.child(picture).child(over))
}
