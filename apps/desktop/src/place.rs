//! Where the window stood and how large it was, so that it opens there again.

use rune::{Tx, WindowPlacement};
use serde::{Deserialize, Serialize};

use crate::app::App;

/// In pixels of the desktop, as the system counts them.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Place {
    at: (i32, i32),
    size: (u32, u32),
    /// How many of them make a point.
    scale: f64,
    /// It filled the display. The rest says what it goes back to.
    maximized: bool,
}

impl Place {
    /// Where the window opens. Without a display that still shows the place, the system chooses one.
    pub fn opened(self) -> WindowPlacement {
        WindowPlacement {
            position: self.at,
            content_size: self.size,
            scale: self.scale,
            maximized: self.maximized,
            ..WindowPlacement::default()
        }
    }

    /// What is kept once the window stands like `now`, after it stood at `before`.
    pub fn after(before: Option<Self>, now: &WindowPlacement) -> Option<Self> {
        if now.minimized {
            return before;
        }
        let maximized = now.maximized && !now.full_screen;
        let frame = if maximized || now.full_screen {
            // Not every system knows what the window goes back to, but it stood there before.
            now.restore.or(before.map(|it| (it.at, it.size)))
        } else {
            Some((now.position, now.content_size))
        };
        let (at, size) = frame.unwrap_or((now.position, now.content_size));
        Some(Self { at, size, scale: now.scale, maximized })
    }
}

/// Where the windows of screens stood, the last one first, each with the name of its screen.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Places(Vec<(String, Place)>);

impl Places {
    /// Copies come and go, so not all of them are kept.
    const MOST: usize = 30;

    pub fn put(&mut self, name: &str, place: Place) {
        if self.0.first().is_some_and(|(first, it)| first == name && *it == place) {
            return;
        }
        self.0.retain(|it| it.0 != name);
        self.0.insert(0, (name.to_owned(), place));
        self.0.truncate(Self::MOST);
    }

    pub fn of(&self, name: &str) -> Option<Place> {
        self.0.iter().find(|it| it.0 == name).map(|it| it.1)
    }

    pub fn last(&self) -> Option<Place> {
        self.0.first().map(|it| it.1)
    }
}

impl App {
    /// The window was moved or its size changed. It is written down with everything else.
    pub fn window_placed(&mut self, now: WindowPlacement, tx: &mut Tx) -> bool {
        self.window_place = Place::after(self.window_place, &now);
        tx.wake_after(std::time::Duration::from_secs(1));
        false
    }
}

/// Whether this run opens where the last one was. One that was told what to do keeps its fixed size.
pub fn is_kept() -> bool {
    const FIXED: [&str; 3] = ["--window-script", "--scene", "--size"];
    let told = |it: std::ffi::OsString| FIXED.iter().any(|flag| it.to_string_lossy().starts_with(flag));
    !rune::is_headless() && !std::env::args_os().any(told)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_places_of_screens_are_kept_by_name_and_not_without_end() {
        let at = |x| Place { at: (x, 0), size: (900, 700), scale: 1.0, maximized: false };
        let mut places = Places::default();
        places.put("rob", at(1));
        places.put("robin", at(2));
        assert_eq!((places.of("rob"), places.of("bobby"), places.last()), (Some(at(1)), None, Some(at(2))));
        places.put("rob", at(3));
        assert_eq!((places.of("rob"), places.last(), places.0.len()), (Some(at(3)), Some(at(3)), 2));
        for it in 0..40 {
            places.put(&it.to_string(), at(it));
        }
        assert_eq!((places.0.len(), places.of("rob")), (Places::MOST, None));
        let read = serde_json::from_str(&serde_json::to_string(&places).unwrap()).unwrap();
        assert_eq!(places, read);
    }

    #[test]
    fn a_full_window_goes_back_to_where_it_was() {
        let now = |position, content_size| WindowPlacement {
            position,
            content_size,
            scale: 1.5,
            ..WindowPlacement::default()
        };
        let stood = Place::after(None, &now((40, 60), (900, 700)));
        assert_eq!(stood.unwrap().opened(), now((40, 60), (900, 700)));

        let full = WindowPlacement { maximized: true, ..now((0, 0), (1920, 1040)) };
        let kept = Place::after(stood, &full).unwrap();
        assert_eq!((kept.at, kept.size, kept.maximized), ((40, 60), (900, 700), true));
        let known = WindowPlacement { restore: Some(((5, 6), (800, 600))), ..full };
        let kept = Place::after(stood, &known).unwrap();
        assert_eq!((kept.at, kept.size, kept.maximized), ((5, 6), (800, 600), true));

        // It never opens over everything, nor out of sight.
        let over = WindowPlacement { full_screen: true, ..full };
        assert_eq!(Place::after(stood, &over), stood);
        let away = WindowPlacement { minimized: true, ..now((-32000, -32000), (0, 0)) };
        assert_eq!(Place::after(stood, &away), stood);
        assert_eq!(Place::after(None, &away), None);
    }
}
