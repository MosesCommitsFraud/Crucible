//! After an update the old daemon still runs, because it outlives its windows. This changes to the new one.

use crucible_kit::Look;
use crucible_theme::icons;
use rune::El;

use crate::app::{App, Connection};
use crate::overview;
use crate::sidebar::sentence;

/// The one this window talks to.
#[derive(Default)]
pub struct Daemon {
    pub version: Option<String>,
    /// It ends as soon as no agent works.
    pub leaving: bool,
}

impl App {
    /// Not if it is newer, so that two installations do not take turns.
    fn daemon_is_old(&self) -> bool {
        let version = self.daemon.version.as_deref().and_then(numbers);
        version.is_some_and(|it| Some(it) < numbers(env!("CARGO_PKG_VERSION")))
    }

    /// Ends the old daemon if that was asked for and nobody works. The link then starts the new one.
    pub fn replace_daemon(&mut self) {
        let busy = overview::working(self).next().is_some()
            || self.state.threads.values().any(|it| !it.background.is_empty());
        if self.daemon.leaving && !busy && self.connection == Connection::Connected {
            self.daemon.leaving = false;
            if let Some(link) = &self.link {
                link.replace_daemon();
            }
        }
    }
}

fn numbers(version: &str) -> Option<Vec<u64>> {
    version.split(['-', '+']).next()?.split('.').map(|it| it.parse().ok()).collect()
}

/// Offers the new one, or says what it waits for. A second press takes that back.
pub fn outdated(app: &App, look: &Look) -> Option<El> {
    let texts = look.texts;
    let said = if app.daemon.leaving { texts.starts_new } else { texts.start_new };
    (app.daemon_is_old() && app.connection == Connection::Connected).then(|| {
        sentence(&icons::REFRESH, said, look).key("outdated").help(texts.start_new_why).on_press(
            |app: &mut App| {
                app.daemon.leaving = !app.daemon.leaving;
                app.replace_daemon();
            },
        )
    })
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
}
