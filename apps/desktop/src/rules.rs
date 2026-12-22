//! Repositories that are asked for as somebody else than the rest of their server.

use crucible_proto::{HostAccount, HostChoice, HostKind, ProjectId};

use crate::app::App;
use crate::others::Thing;

/// What a rule is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum About {
    Owner,
    Repository,
}

/// What is set for one server, with who is signed in there.
pub struct Logins<'a> {
    pub choice: HostChoice,
    pub usable: Vec<&'a str>,
    /// Who it is where nothing is chosen.
    pub active: Option<&'a str>,
}

impl<'a> Logins<'a> {
    pub fn of(host: &str, all: &'a [HostAccount], choice: Option<&HostChoice>) -> Self {
        let own = all.iter().filter(|it| it.host == host && it.variable.is_empty() && it.works);
        let own: Vec<&HostAccount> = own.collect();
        let active = own.iter().find(|it| it.active).or(own.first()).map(|it| it.name.as_str());
        let usable = own.iter().map(|it| it.name.as_str()).collect();
        Self { choice: choice.cloned().unwrap_or_default(), usable, active }
    }

    /// Who asks for `owner/name` as it is now. An owner alone, or nothing, leaves out what is more exact.
    pub fn asking(&self, path: &str) -> Option<&str> {
        let mut chosen = self.choice.accounts_for(path);
        chosen.find(|it| self.usable.contains(it)).or(self.active)
    }

    /// Whom a new rule starts with: somebody else than now.
    fn other(&self, about: About, name: &str) -> Option<&'a str> {
        let now = self.asking(if about == About::Owner { "" } else { name });
        self.usable.iter().find(|it| Some(**it) != now).or(self.usable.first()).copied()
    }

    /// The owners first.
    pub fn rules(&self) -> Vec<(About, &str, &str)> {
        let owners = self.choice.owners.iter().map(|(name, who)| (About::Owner, name.as_str(), who.as_str()));
        let repositories = self.choice.repositories.iter();
        owners
            .chain(repositories.map(|(name, who)| (About::Repository, name.as_str(), who.as_str())))
            .collect()
    }
}

impl App {
    pub fn github_accounts(&self) -> Option<&[HostAccount]> {
        let (_, seen) = self.forges.known.as_ref()?;
        seen.iter().find(|it| it.kind == HostKind::Github).map(|it| it.accounts.as_slice())
    }

    pub fn change_host(&mut self, host: &str, change: impl FnOnce(&mut HostChoice)) {
        self.set_repos(|repos| {
            let choice = repos.hosts.entry(host.to_owned()).or_default();
            change(choice);
            if *choice == HostChoice::default() {
                repos.hosts.remove(host);
            }
        });
        self.ask_forges();
    }

    /// The server of a project here and its `owner/name` there, in small letters.
    pub fn repository_of(&self, project: ProjectId) -> Option<(String, String)> {
        if self.home_of(Thing::Project(project)).is_some() {
            return None;
        }
        let home = self.list.kin.get(&project)?.home.as_ref()?.to_lowercase();
        let (host, path) = home.split_once('/')?;
        (path.split('/').count() == 2).then(|| (host.to_owned(), path.to_owned()))
    }

    /// The owners and repositories of the projects there that have no rule yet.
    pub fn without_rule(&self, host: &str) -> Vec<(About, String)> {
        let choice = self.state.repos.hosts.get(host);
        let ruled = |about: About, name: &str| {
            choice.is_some_and(|it| match about {
                About::Owner => it.owners.contains_key(name),
                About::Repository => it.repositories.contains_key(name),
            })
        };
        let there =
            self.state.projects.keys().filter_map(|it| self.repository_of(*it)).filter(|it| it.0 == host);
        let mut all: Vec<_> = there
            .flat_map(|(_, path)| {
                let owner = path.split('/').next().unwrap_or_default().to_owned();
                [(About::Owner, owner), (About::Repository, path)]
            })
            .filter(|(about, name)| !ruled(*about, name))
            .collect();
        all.sort();
        all.dedup();
        all
    }

    pub fn add_rule(&mut self, host: &str, about: About, name: &str) {
        let logins =
            Logins::of(host, self.github_accounts().unwrap_or_default(), self.state.repos.hosts.get(host));
        if let Some(who) = logins.other(about, name).map(str::to_owned) {
            self.set_rule(host, about, name, Some(who));
        }
    }

    /// Without an account it goes as the rest of the server does.
    pub fn set_rule(&mut self, host: &str, about: About, name: &str, account: Option<String>) {
        self.change_host(host, |choice| {
            let rules = match about {
                About::Owner => &mut choice.owners,
                About::Repository => &mut choice.repositories,
            };
            match account {
                Some(account) => drop(rules.insert(name.to_lowercase(), account)),
                None => drop(rules.remove(name)),
            }
        });
    }
}
