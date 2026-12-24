//! After an update the old daemon still runs, because it outlives its windows. This changes to the new one: by itself
//! if nothing runs in the old one, otherwise when the user asks for it.

use crucible_kit::{Button, Kind, Look, Size, Texts};
use crucible_proto::Time;
use crucible_theme::icons;
use rune::El;

use crate::app::{App, Connection};
use crate::overview;
use crate::sidebar::{Tone, asks, sentence};

/// The one this window talks to.
#[derive(Default)]
pub struct Daemon {
    pub version: Option<String>,
    /// From when its program is. `None` if it is from before that was said.
    pub built: Option<Time>,
    /// From when the one is that this window would start, if it starts any.
    pub ours: Option<Time>,
    /// It has said which terminals are open.
    pub counted: bool,
    /// It ends as soon as no agent works.
    pub leaving: bool,
    /// This window has replaced one by itself. It never does so twice, so that nothing goes round in circles.
    pub replaced: bool,
}

impl Daemon {
    pub fn met(&mut self, version: String, built: Option<Time>) {
        *self =
            Self { version: Some(version), built, counted: false, leaving: false, ..std::mem::take(self) };
    }
}

impl App {
    /// Not if it is newer, so that two installations do not take turns.
    fn daemon_is_old(&self) -> bool {
        let version = self.daemon.version.as_deref().and_then(numbers);
        let own = numbers(OWN);
        match version {
            None => false,
            // `None` is less than any time: one that does not say it is from before.
            Some(version) if Some(&version) == own.as_ref() => {
                self.daemon.ours.is_some() && self.daemon.built < self.daemon.ours
            }
            version => version < own,
        }
    }

    /// Ends the old daemon if nobody works, and either nothing would be lost or it was asked for. The link then
    /// starts the new one.
    pub fn replace_daemon(&mut self) {
        let busy = overview::working(self).next().is_some()
            || self.state.threads.values().any(|it| !it.background.is_empty());
        if busy || self.connection != Connection::Connected {
            return;
        }
        // Only where this window starts the daemon itself, and knows about the terminals.
        let idle = self.daemon.ours.is_some() && self.daemon.counted && self.terminals.is_empty();
        let alone = idle && !self.daemon.replaced && self.daemon_is_old();
        if self.daemon.leaving || alone {
            self.daemon.leaving = false;
            self.daemon.replaced = true;
            if let Some(link) = &self.link {
                link.replace_daemon();
            }
        }
    }
}

/// The version of this window and of the daemon that comes with it.
pub const OWN: &str = env!("CARGO_PKG_VERSION");

pub fn numbers(version: &str) -> Option<Vec<u64>> {
    version.split(['-', '+']).next()?.split('.').map(|it| it.parse().ok()).collect()
}

/// The words that offer the new one, or say what it waits for.
fn offer(app: &App, texts: &Texts) -> Option<&'static str> {
    let old = app.daemon_is_old() && app.connection == Connection::Connected;
    old.then_some(if app.daemon.leaving { texts.starts_new } else { texts.start_new })
}

/// A second press takes it back.
fn change(app: &mut App) {
    app.daemon.leaving = !app.daemon.leaving;
    app.replace_daemon();
}

pub fn outdated(app: &App, look: &Look) -> Option<El> {
    let said = offer(app, look.texts)?;
    let sentence = asks(sentence(&icons::REFRESH, said, Tone::Warning, look), look).key("outdated");
    Some(sentence.help(look.texts.start_new_why).on_press(change))
}

/// The same as a button.
pub fn replaces(app: &App, look: &Look) -> Option<El> {
    let said = offer(app, look.texts)?;
    let button = Button::new(said).kind(Kind::Outline).size(Size::Sm).help(look.texts.start_new_why);
    Some(button.build(look, change).key("newer"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_older_daemon_is_replaced() {
        let mut app = App::new();
        for (version, old) in
            [("0.0.0", true), (env!("CARGO_PKG_VERSION"), false), ("100.0.0-beta.1", false), ("what", false)]
        {
            app.daemon.version = Some(version.into());
            assert_eq!(app.daemon_is_old(), old, "{version}");
        }
        assert!(numbers("0.9.0") < numbers("0.10.0"));
    }

    #[test]
    fn of_the_same_version_the_one_built_before_is_old() {
        let mut app = App::new();
        app.daemon.version = Some(env!("CARGO_PKG_VERSION").into());
        for (ours, built, old) in [
            (Some(2), Some(1), true),
            (Some(2), None, true),
            (Some(2), Some(2), false),
            (Some(2), Some(3), false),
            (None, None, false),
        ] {
            (app.daemon.ours, app.daemon.built) = (ours, built);
            assert_eq!(app.daemon_is_old(), old, "{ours:?} {built:?}");
        }
    }
}
