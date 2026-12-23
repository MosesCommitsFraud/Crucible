//! Pictures and recordings of a page that the user takes, made like those of agents.

use std::path::PathBuf;

use crucible_proto::{BrowserDownload, BrowserTab, BrowserTaken, Failure, FailureKind};

use super::agents::{Tab, new_file};
use super::{Browsers, Place, failed, tabs};

/// What the user presses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Take {
    Picture,
    Film,
    /// Ends the recording.
    Filmed,
}

impl Browsers {
    /// The tab the user watches. It does not become the one that agents used last.
    async fn watched(&self, place: Place, id: &str) -> Result<Tab, Failure> {
        let browser = self.of(place).await?;
        let all = tabs(&browser).await?;
        let reach = self.reach(&browser, id, &all).await?;
        Ok(Tab { reach, id: id.to_owned(), told: self.told.clone(), dialogs: self.dialogs.clone() })
    }

    /// Does it, and says what became of it and where the file is.
    pub(super) async fn take(&self, place: Place, tab: &str, wish: Take) -> (BrowserTaken, Option<PathBuf>) {
        let done = match wish {
            Take::Picture => self.shoot(place, tab).await.map(|it| Some((it, false))),
            Take::Film => self.begin_film(place, tab).await.map(|()| None),
            Take::Filmed => self.end_film(place, tab).await.map(Some),
        };
        match done {
            Ok(Some((path, cut))) => {
                let id = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                let film = wish == Take::Filmed;
                let name = id.replacen(tab, if film { "recording" } else { "screenshot" }, 1);
                let file = BrowserDownload { id, name };
                let there = path.to_string_lossy().into_owned();
                (BrowserTaken::There { file, path: there, film, cut }, Some(path))
            }
            Ok(None) => (BrowserTaken::Films, None),
            Err(failure) => (BrowserTaken::Failed { said: failure.message }, None),
        }
    }

    async fn shoot(&self, place: Place, tab: &str) -> Result<PathBuf, Failure> {
        let tab = self.watched(place, tab).await?;
        let picture = async { tab.reach.browser.picture(&tab.reach.session).await.map_err(failed) };
        let png = tab.unless_asked(picture).await?;
        let path = new_file(&self.shots, &tab.id, "png")?;
        std::fs::write(&path, png).map_err(failed)?;
        Ok(path)
    }

    async fn begin_film(&self, place: Place, tab: &str) -> Result<(), Failure> {
        let tab = self.watched(place, tab).await?;
        // Pressed twice, it still is one.
        if self.films_for_user(&tab.id).await { Ok(()) } else { self.film(place, &tab, true).await }
    }

    /// Whether it ends early, as it got too large, comes with it.
    async fn end_film(&self, place: Place, tab: &str) -> Result<(PathBuf, bool), Failure> {
        let film = {
            let mut films = self.films.lock().await;
            let at = films.iter().position(|it| it.by_user && it.tab == tab);
            at.map(|at| films.remove(at))
        };
        let nothing = || Failure::new(FailureKind::Conflict, "nothing is being recorded there");
        let tab = self.watched(place, tab).await.ok();
        film.ok_or_else(nothing)?.stop(tab.as_ref(), &self.shots).await
    }

    pub(super) async fn films_for_user(&self, tab: &str) -> bool {
        self.films.lock().await.iter().any(|it| it.by_user && it.tab == tab && !it.is_over())
    }

    /// Ends recordings of the user whose tab in this browser is gone, as nobody can end them any more.
    pub(super) async fn forget_films(&self, place: Place, all: &[BrowserTab]) {
        let gone: Vec<_> = {
            let mut films = self.films.lock().await;
            let (gone, kept) = films
                .drain(..)
                .partition(|it| it.by_user && it.place == place && all.iter().all(|tab| tab.id != it.tab));
            *films = kept;
            gone
        };
        for film in gone {
            film.forget().await;
        }
    }
}
