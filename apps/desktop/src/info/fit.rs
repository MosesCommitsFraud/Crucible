//! How much the card with the details of a thread shows where there is little height for it.

use std::cell::{Cell, RefCell};

use crucible_proto::ThreadId;
use rune::El;

use super::face::{Extent, Face};
use super::items::Items;
use super::order::Order;
use crate::app::App;

/// There is no card beside the chat with less height than this.
pub const LEAST: f32 = 160.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Density {
    #[default]
    Full,
    /// Without what goes on around the thread, and where it works unless the line that opens its folder says so.
    Compact,
    /// Also without that line.
    Essential,
}

/// What the card is about: another thread or another choice is measured anew.
type Subject = (Option<ThreadId>, Order, Items, Face);

#[derive(Debug)]
struct List {
    key: &'static str,
    high: f32,
    /// It is in what was built last.
    shown: bool,
}

#[derive(Debug, Default)]
struct Measured {
    high: f32,
    /// The lists in it. They grow and are scrolled, so they push nothing else out.
    lists: Vec<List>,
}

impl Measured {
    fn needs(&self) -> f32 {
        self.high - self.lists.iter().filter(|it| it.shown).map(|it| it.high).sum::<f32>()
    }
}

#[derive(Default)]
pub struct Fit {
    subject: RefCell<Option<Subject>>,
    /// How high it is in full, and compact.
    measured: RefCell<[Measured; 2]>,
    density: Cell<Density>,
}

impl Fit {
    pub fn density(&self) -> Density {
        self.density.get()
    }

    /// Chooses for this much height, unless the user has. Which lists there are is said anew.
    pub fn choose(&self, high: f32, extent: Extent, subject: Subject) {
        let mut measured = self.measured.borrow_mut();
        if self.subject.borrow().as_ref() != Some(&subject) {
            *measured = Default::default();
            *self.subject.borrow_mut() = Some(subject);
        }
        let [full, compact] = &*measured;
        let density = match extent {
            Extent::Fitting => density(high, full.needs(), compact.needs()),
            Extent::Full => Density::Full,
            Extent::Compact => Density::Compact,
        };
        self.density.set(density);
        if let Some(it) = measured.get_mut(density as usize) {
            it.lists.iter_mut().for_each(|it| it.shown = false);
        }
    }

    /// Says whether that changes how much is shown.
    fn measure(&self, density: Density, key: Option<&'static str>, high: f32) -> bool {
        let mut measured = self.measured.borrow_mut();
        let Some(it) = measured.get_mut(density as usize) else { return false };
        let before = match key {
            None => &mut it.high,
            Some(key) => match it.lists.iter_mut().find(|it| it.key == key) {
                Some(it) => &mut it.high,
                None => return false,
            },
        };
        std::mem::replace(before, high) != high
    }
}

fn density(high: f32, full: f32, compact: f32) -> Density {
    if full <= high {
        Density::Full
    } else if compact <= high {
        Density::Compact
    } else {
        Density::Essential
    }
}

/// All that is in the card.
pub fn whole(app: &App, content: El) -> El {
    measured(app, None, content)
}

/// A list that does not count.
pub fn list(app: &App, key: &'static str, list: El) -> El {
    let fit = &app.details.fit;
    if let Some(it) = fit.measured.borrow_mut().get_mut(fit.density() as usize) {
        match it.lists.iter_mut().find(|it| it.key == key) {
            Some(it) => it.shown = true,
            None => it.lists.push(List { key, high: 0.0, shown: true }),
        }
    }
    measured(app, Some(key), list)
}

fn measured(app: &App, key: Option<&'static str>, it: El) -> El {
    let density = app.details.fit.density();
    it.on_layout_tx(move |app: &mut App, [_, _, _, high], tx| {
        if !app.details.fit.measure(density, key, high) {
            tx.live_only();
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_fits_is_shown() {
        assert_eq!(density(300.0, 0.0, 0.0), Density::Full, "nothing was measured yet");
        assert_eq!(density(300.0, 300.0, 0.0), Density::Full);
        assert_eq!(density(299.0, 300.0, 0.0), Density::Compact);
        assert_eq!(density(299.0, 300.0, 200.0), Density::Compact);
        assert_eq!(density(199.0, 300.0, 200.0), Density::Essential);
    }
}
