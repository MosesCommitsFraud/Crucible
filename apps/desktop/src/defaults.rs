//! What new threads and new projects start with, as the user set it.

use std::path::PathBuf;

use crucible_proto::{Chosen, Command, Defaults, Mode, ProjectId};
use rune::TextEdit;

use crate::app::{App, Setup};
use crate::picker::{Wish, can_work, with_model};

impl App {
    /// It holds here at once, so that whatever is set next builds on it before the daemon answered.
    pub fn set_defaults(&mut self, change: impl FnOnce(&mut Defaults)) {
        let mut next = self.state.defaults.clone();
        change(&mut next);
        if next != self.state.defaults {
            self.state.defaults = next.clone();
            self.run(Command::SetDefaults { defaults: next });
            self.defaults_known();
        }
    }

    /// They changed, here or in another window.
    pub fn defaults_known(&mut self) {
        self.read_laters();
        if !self.folder.focused {
            self.folder = TextEdit::new(self.state.defaults.folder.clone());
        }
        self.start_again();
    }

    /// The one for new threads is that of the project whose settings are shown.
    pub fn default_model(&self, wish: Wish) -> Option<&Chosen> {
        let own = self.scope().and_then(|it| self.state.defaults.projects.get(&it));
        match wish {
            Wish::Message => None,
            Wish::Start => own.and_then(|it| it.model.as_ref()).or(self.state.defaults.start.model.as_ref()),
            Wish::Fallback => self.state.defaults.fallback.as_ref(),
            Wish::Writer => self.writing.as_ref()?.writing.writer.as_ref(),
            Wish::ForgeWriter => self.writing.as_ref()?.writing.forge_writer.as_ref(),
            Wish::GuideWriter => self.writing.as_ref()?.writing.guide_writer.as_ref(),
        }
    }

    /// `None` leaves it to Crucible.
    pub fn choose_default(&mut self, wish: Wish, chosen: Option<Chosen>) {
        match wish {
            Wish::Message => {}
            Wish::Start => self.change_start(|it| it.model = chosen),
            Wish::Fallback => self.set_defaults(|it| it.fallback = chosen),
            Wish::Writer => self.set_writing(|it| it.writer = chosen),
            Wish::ForgeWriter => self.set_writing(|it| it.forge_writer = chosen),
            Wish::GuideWriter => self.set_writing(|it| it.guide_writer = chosen),
        }
    }

    /// Something a new thread starts with is known now. What the user chose for this one stays.
    pub fn start_again(&mut self) {
        if !self.wished {
            self.start_as_set();
        }
    }

    /// A new thread starts with what is set for its project. Without a model there, it is the one chosen in the project
    /// last.
    pub fn start_as_set(&mut self) {
        if self.open.is_some() {
            return;
        }
        let start = self.state.defaults.start(self.project());
        self.stands_in = None;
        let last = self.project.and_then(|it| self.usual.get(&it)).cloned();
        let last = last.map(|(account, model)| {
            let Setup { effort, extras, .. } = self.setup.clone();
            Chosen { account, model, effort, extras }
        });
        if !start.model.is_some_and(|it| self.begin_with(&it))
            && let Some(last) = last
        {
            self.begin_with(&last);
        }
        let mode = self.usual_mode(self.project());
        let can = self.account().is_none_or(|it| it.capabilities.modes.contains(&mode));
        self.setup.mode = if can { mode } else { Default::default() };
        self.apart = start.apart.unwrap_or_default();
        self.beside = None;
        self.take_fallback();
    }

    /// What a new thread of the project may do.
    pub fn usual_mode(&self, project: Option<ProjectId>) -> Mode {
        self.state.defaults.start(project).mode.unwrap_or_default()
    }

    /// Whether it can work, which it does from now on in a new thread.
    pub fn begin_with(&mut self, chosen: &Chosen) -> bool {
        let account = self.accounts_here().iter().find(|it| it.id == chosen.account);
        let Some(account) = account.filter(|it| can_work(self, Wish::Message, it)) else { return false };
        if account.models.iter().all(|it| it.id != chosen.model) {
            return false;
        }
        let Chosen { effort, extras, .. } = chosen.clone();
        let setup = Setup { effort, extras, ..self.setup.clone() };
        self.setup = with_model(setup, account, &chosen.model);
        self.account = Some(chosen.account.clone());
        self.look_at_skills();
        true
    }

    /// The one for that takes over while the account of a new thread has used up its limit.
    pub fn take_fallback(&mut self) {
        let Some(fallback) = self.state.defaults.fallback.clone() else { return };
        let Some((account, model)) = crate::picker::picked(self, Wish::Message) else { return };
        if self.open.is_some() || !self.used_up(&account.id) || self.used_up(&fallback.account) {
            return;
        }
        let Setup { effort, extras, .. } = self.setup.clone();
        let before = Chosen { account: account.id.clone(), model: model.id.clone(), effort, extras };
        if self.begin_with(&fallback) {
            self.stands_in = Some(before);
        }
    }

    /// Back to the model that the fallback stands in for.
    pub fn use_default(&mut self) {
        if let Some(before) = self.stands_in.take() {
            self.begin_with(&before);
            self.wished = true;
        }
    }

    /// The folder where one looks for new projects first.
    pub fn projects_folder(&self) -> PathBuf {
        let folder = self.state.defaults.folder.trim();
        from_home(if folder.is_empty() { "~" } else { folder })
    }

    pub fn keep_folder(&mut self) {
        let folder = self.folder.text.trim().to_owned();
        self.set_defaults(|it| it.folder = folder);
    }
}

/// A path of this computer that may begin with the sign for the home folder.
pub fn from_home(path: &str) -> PathBuf {
    match path.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with(['/', '\\']) => {
            let home = std::env::home_dir().unwrap_or_default();
            home.join(rest.trim_start_matches(['/', '\\']))
        }
        _ => PathBuf::from(path),
    }
}

/// The folders `host/owner/name` for a repository with that address, if it says all of it.
pub fn by_host(address: &str) -> Option<PathBuf> {
    let address = address.trim().trim_end_matches(['/', '\\']);
    let (host, path) = match address.split_once("://") {
        Some((_, rest)) => rest.split_once('/')?,
        // As ssh writes it. One letter before the colon is a drive.
        None => address.split_once(':').filter(|it| it.0.len() > 1)?,
    };
    let host = host.rsplit('@').next()?;
    let host = host.split_once(':').map_or(host, |it| it.0);
    let path = path.trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    let usable = |it: &str| !it.is_empty() && it != "." && it != ".." && !it.contains(['\\', ':']);
    let parts: Vec<_> = std::iter::once(host).chain(path.split('/')).collect();
    (parts.len() > 2 && parts.iter().all(|it| usable(it))).then(|| parts.iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_repository_has_a_folder_by_where_it_is() {
        let of = |it| by_host(it).map(|it| it.to_string_lossy().replace('\\', "/"));
        let here = Some("example.com/ada/engine".to_owned());
        assert_eq!(of("https://example.com/ada/engine.git"), here);
        assert_eq!(of("https://ada@example.com:8443/ada/engine/"), here);
        assert_eq!(of("git@example.com:ada/engine.git"), here);
        assert_eq!(of("ssh://git@example.com:22/ada/engine"), here);
        assert_eq!(
            of("https://example.com/group/sub/engine").as_deref(),
            Some("example.com/group/sub/engine")
        );
        for it in
            ["", "engine", "C:/code/engine", "https://example.com/engine", "https://example.com/../engine"]
        {
            assert_eq!(of(it), None, "{it}");
        }
    }
}
