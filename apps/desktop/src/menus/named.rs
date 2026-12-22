//! What an at sign names besides files and threads: computers, models and projects. Each needs a word, for the sign
//! alone is for files.

use crucible_proto::machine::Machine;
use crucible_proto::{Account, Model, ProjectId};
use rune::{Color, Icon};

use super::{Offer, search};
use crate::agents::models::is_hidden;
use crate::app::App;
use crate::emblem;
use crate::handing::Home;
use crate::others::Thing;

const MODELS: usize = 8;
const PROJECTS: usize = 5;

impl App {
    /// The computer that what is written goes to.
    pub fn home_here(&self) -> Home {
        self.elsewhere().map(|it| it.address.clone())
    }

    pub fn machine_named(&self, id: &str) -> Option<&Machine> {
        self.host(&self.home_here(), id).map(|it| &it.machine)
    }

    pub fn model_named(&self, account: &str, model: &str) -> Option<(&Account, &Model)> {
        let account = self.accounts_here().iter().find(|it| it.id == account)?;
        Some((account, account.models.iter().find(|it| it.id == model)?))
    }

    pub fn logo_of(&self, account: &str) -> Option<(&'static Icon, Option<Color>)> {
        let found = self.accounts_here().iter().chain(&self.accounts).find(|it| it.id == account);
        found.map(|it| emblem::logo(&it.provider))
    }

    /// Those the user lets agents use. An answer names none.
    pub(super) fn machines_like(&self, word: &str) -> Vec<Offer> {
        if word.is_empty() || self.question().is_some() {
            return Vec::new();
        }
        let known = self.hosts.known.get(&self.home_here()).into_iter().flatten().map(|it| &it.machine);
        let found = known.filter(|it| it.agents.any() && it.name.to_lowercase().contains(word));
        found.map(|it| Offer::Machine(it.id.clone())).collect()
    }

    pub(super) fn models_like(&self, word: &str) -> Vec<Offer> {
        let project = self.named_project();
        let works = |it: &&Account| it.problem.is_none() && it.same_as.is_none() && !it.off_in(project);
        let accounts = self.accounts_here().iter().filter(works);
        let all = accounts.flat_map(|account| account.models.iter().map(move |model| (account, model)));
        // The bracket would end the link too early.
        let all = all.filter(|it| !is_hidden(self, it.0, it.1) && !it.1.id.contains(')'));
        search::models(all, word, MODELS)
    }

    pub(super) fn projects_like(&self, word: &str) -> Vec<Offer> {
        if word.is_empty() || !self.can_mention() {
            return Vec::new();
        }
        let home = self.home_here();
        let folder = |root: &str| root.rsplit(['/', '\\']).next().unwrap_or_default().to_lowercase();
        let found = self.state.projects.values().filter(|it| {
            self.home_of(Thing::Project(it.id)) == home
                && (it.name.to_lowercase().contains(word) || folder(&it.root).contains(word))
        });
        let mut found: Vec<(&str, ProjectId)> = found.map(|it| (it.name.as_str(), it.id)).collect();
        found.sort();
        found.into_iter().take(PROJECTS).map(|it| Offer::Project(it.1)).collect()
    }
}
