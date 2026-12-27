//! How the user wants screens over RDP: what is heard of them, whether both computers share a clipboard, who gets the
//! shortcuts of the system, and how large and how sharp things are.

use crucible_kit::Look;
use crucible_rdp::Room;
use rune::El;
use serde::{Deserialize, Serialize};

use super::{Live, lock};
use crate::app::App;
use crate::settings::{Pick, group, setting};

const WIDE: f32 = 176.0;
/// The choices for [`Wishes::scale`], the usual first. RDP has nothing smaller.
const SCALES: [u16; 5] = [100, 125, 150, 175, 200];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Wishes {
    pub sound: bool,
    pub clipboard: bool,
    /// The Windows key, Alt+Tab and the like go there instead of to the system here.
    pub keys: bool,
    /// How many percent of the size that they have here things have there.
    pub scale: u16,
    /// With every pixel of a display on which things are enlarged.
    pub sharp: bool,
}

impl Default for Wishes {
    fn default() -> Self {
        Self { sound: true, clipboard: true, keys: true, scale: SCALES[0], sharp: true }
    }
}

/// The room for a picture, in points, and how many pixels of the display each has.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub size: [f32; 2],
    pub pixels: f32,
}

impl Wishes {
    /// How many pixels of the desktop a point gets.
    pub fn pixels(self, place: Place) -> f32 {
        if self.sharp { place.pixels } else { place.pixels.min(1.0) }
    }

    /// None while there is no room at all.
    pub fn room(self, place: Place) -> Option<Room> {
        let pixels = self.pixels(place);
        let [width, height] =
            place.size.map(|it| (it * pixels).round().clamp(0.0, f32::from(u16::MAX)) as u16);
        let scale = (pixels * f32::from(self.scale)).round() as u32;
        (width > 0 && height > 0).then_some(Room { width, height, scale })
    }
}

impl Live {
    /// Whatever is shown already follows at once.
    fn wish(&mut self, wishes: Wishes) {
        let it = &mut self.remote;
        if it.wishes == wishes {
            return;
        }
        it.wishes = wishes;
        if let Some(desktop) = &it.desktop {
            wishes.tell(desktop);
            if let Some(room) = it.room() {
                desktop.fit(room);
            }
        }
    }
}

impl Wishes {
    pub fn tell(self, desktop: &crucible_rdp::Desktop) {
        desktop.mute(!self.sound);
        desktop.keep_apart(!self.clipboard);
    }
}

impl App {
    pub fn tell_screens_wishes(&self) {
        let shown = self.screen.iter().map(|it| &it.live);
        for live in shown.chain(self.own_screens.all.iter().map(|it| &it.live)) {
            lock(live).wish(self.settings.screens);
        }
    }
}

/// The settings for it.
pub fn group_of(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let (texts, now, usual) = (look.texts, app.settings.screens, Wishes::default());
    let switches = &[texts.off, texts.on];
    let sound = setting(
        look,
        "sound",
        texts.screen_sound,
        Some(texts.screen_sound_detail),
        switches,
        (Some(now.sound.into()), Some(usual.sound.into())),
        |app, at, _| app.settings.screens.sound = at == 1,
    );
    let clipboard = setting(
        look,
        "clipboard",
        texts.screen_clipboard,
        Some(texts.screen_clipboard_detail),
        switches,
        (Some(now.clipboard.into()), Some(usual.clipboard.into())),
        |app, at, _| app.settings.screens.clipboard = at == 1,
    );
    let keys = setting(
        look,
        "keys",
        texts.screen_keys,
        Some(texts.screen_keys_detail),
        switches,
        (Some(now.keys.into()), Some(usual.keys.into())),
        |app, at, _| app.settings.screens.keys = at == 1,
    );
    let percents = SCALES.map(|it| format!("{it}{}", texts.percent));
    let choices = percents.each_ref().map(String::as_str);
    let scale = Pick {
        key: "scale",
        name: texts.screen_scale,
        detail: Some(texts.screen_scale_detail),
        choices: &choices,
        chosen: SCALES.iter().position(|it| *it == now.scale),
        usual: 0,
        wide: WIDE,
        picture: None,
    };
    let scale = scale.build(app, look, layer, |app, at, _| {
        app.settings.screens.scale = SCALES.get(at).copied().unwrap_or(SCALES[0]);
    });
    let sharp = setting(
        look,
        "sharp",
        texts.screen_sharp,
        Some(texts.screen_sharp_detail),
        switches,
        (Some(now.sharp.into()), Some(usual.sharp.into())),
        |app, at, _| app.settings.screens.sharp = at == 1,
    );
    group(look, "screens", Some(texts.screens), vec![sound, clipboard, keys, scale, sharp])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_desktop_gets_the_room_and_the_scale_that_the_user_wants() {
        let place = Place { size: [800.0, 600.0], pixels: 1.5 };
        let room = |wishes: Wishes| wishes.room(place).map(|it| (it.width, it.height, it.scale));
        let usual = Wishes::default();
        assert_eq!(room(usual), Some((1200, 900, 150)));
        assert_eq!(room(Wishes { sharp: false, ..usual }), Some((800, 600, 100)));
        assert_eq!(room(Wishes { scale: 200, ..usual }), Some((1200, 900, 300)));
        assert_eq!(usual.room(Place { size: [0.0, 9.0], pixels: 1.0 }), None);
    }

    #[test]
    fn an_open_screen_hears_of_a_change() {
        let shown = super::super::Shown::Vm("bob".into());
        let mut app = App::new();
        app.screen = Some(super::super::Screen::still_remote(None, shown, rune::Pixels::new()));
        app.settings.screens.sound = false;
        app.tell_screens_wishes();
        assert!(!lock(&app.screen.as_ref().unwrap().live).remote.wishes.sound);
    }
}
