//! Puts the repository of the open thread on a server that it is on none of yet: where, what it is called there, and
//! what came of it. How that is drawn is in the file beside this one.

pub mod view;

use crucible_proto::{Failure, ForgeHost, HostKind, Publish, Published, ThreadId, Time};
use rune::{TextEdit, Tx};

use crate::app::App;
use crate::settings::Page;

pub use view::dialog;

/// The field for the name of the repository.
const NAME: &str = "publish-name";
/// What the server is called here, unless the user says something else.
pub const REMOTE: &str = "origin";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Step {
    #[default]
    Host,
    Repository,
    Summary,
}

pub struct Publishing {
    /// `None` until the daemon said which there are. Those somebody is signed in at come first.
    pub hosts: Option<Vec<ForgeHost>>,
    pub chosen: Option<HostKind>,
    pub step: Step,
    pub name: TextEdit,
    /// What the name began with. If the user wrote something else, it stays whatever server is chosen.
    suggested: String,
    pub public: bool,
    /// The rest of what can be said is open.
    pub more: bool,
    pub remote: TextEdit,
    pub https: bool,
    /// Since when it is on its way.
    pub since: Option<Time>,
    pub problem: Option<Failure>,
    pub done: Option<Published>,
}

impl Default for Publishing {
    fn default() -> Self {
        Self {
            hosts: None,
            chosen: None,
            step: Step::default(),
            name: TextEdit::default(),
            suggested: String::new(),
            public: false,
            more: false,
            remote: TextEdit::new(REMOTE),
            https: false,
            since: None,
            problem: None,
            done: None,
        }
    }
}

impl Publishing {
    pub fn host(&self) -> Option<&ForgeHost> {
        self.hosts.iter().flatten().find(|it| Some(it.kind) == self.chosen && it.account.is_some())
    }

    fn is_named(&self) -> bool {
        let mut parts = self.name.text.split('/').map(str::trim);
        if self.chosen == Some(HostKind::Azure) {
            // The names of projects there often have spaces.
            return parts.clone().count() == 3 && parts.all(|it| !it.is_empty());
        }
        parts.clone().count() > 1 && parts.all(|it| !it.is_empty() && !it.contains(' '))
    }

    pub fn is_ready(&self) -> bool {
        self.since.is_none() && self.host().is_some() && self.is_named()
    }

    fn choose(&mut self, kind: HostKind) {
        self.chosen = Some(kind);
        if self.name.text == self.suggested {
            // An account may be called by its whole name or its mail, which are no part of an address.
            let account = self.host().and_then(|it| it.account.as_deref());
            let account = account.filter(|it| !it.is_empty() && !it.contains([' ', '@']));
            self.suggested = account.map(|it| format!("{it}/")).unwrap_or_default();
            self.name = TextEdit::new(self.suggested.clone());
            self.name.set_caret(self.name.text.len());
        }
    }

    /// Keeps to the server that was chosen, if somebody is signed in there.
    fn know(&mut self, mut hosts: Vec<ForgeHost>) {
        hosts.sort_by_key(|it| (it.account.is_none(), it.kind.name()));
        self.hosts = Some(hosts);
        if self.host().is_none()
            && let Some(first) = self.hosts.iter().flatten().find(|it| it.account.is_some())
        {
            self.choose(first.kind);
        }
    }
}

impl App {
    pub fn start_publish(&mut self) {
        if let (Some(thread), Some(leaving), Some(link)) = (self.open, &mut self.leaving, &self.link) {
            leaving.publish = Some(Publishing::default());
            link.forge_hosts(Some(thread));
        }
    }

    fn publishing(&mut self) -> Option<&mut Publishing> {
        self.leaving.as_mut()?.publish.as_mut()
    }

    pub fn forge_hosts_known(&mut self, found: Result<Vec<ForgeHost>, Failure>) {
        let repos = self.state.repos.clone();
        if let Ok(hosts) = &found
            && self.hosts_for_project(hosts)
        {
            return;
        }
        let Some(publishing) = self.publishing() else { return };
        match found {
            // Which ones there are to choose from is up to the user.
            Ok(mut hosts) => {
                hosts.retain(|it| repos.offers(it.kind));
                publishing.know(hosts);
            }
            Err(problem) => {
                publishing.hosts = Some(Vec::new());
                self.problem = Some(problem);
            }
        }
    }

    pub fn published(&mut self, thread: ThreadId, result: Result<Published, Failure>) {
        if self.open == Some(thread)
            && let Some(publishing) = self.publishing()
        {
            publishing.since = None;
            match result {
                Ok(done) => (publishing.done, publishing.step) = (Some(done), Step::Summary),
                Err(problem) => publishing.problem = Some(problem),
            }
        }
        if self.open == Some(thread) {
            self.look_at_front();
        }
    }

    /// What is under way goes on, but nobody waits for it any more.
    fn end_publish(&mut self) {
        if let Some(leaving) = &mut self.leaving {
            leaving.publish = None;
        }
    }

    fn step_back(&mut self) {
        match self.publishing() {
            Some(it) if it.step == Step::Repository => it.step = Step::Host,
            _ => self.end_publish(),
        }
    }

    fn step_on(&mut self, tx: &mut Tx) {
        if let Some(publishing) = self.publishing().filter(|it| it.host().is_some()) {
            publishing.step = Step::Repository;
            tx.focus_when_shown(NAME, false);
        }
    }

    pub fn choose_forge(&mut self, kind: HostKind) {
        if let Some(publishing) = self.publishing() {
            publishing.choose(kind);
        }
    }

    fn set_up_forge(&mut self) {
        self.end_publish();
        self.show_page(Page::SourceControl);
    }

    fn publish_name(&mut self) -> &mut TextEdit {
        let leaving = self.leaving.get_or_insert_default();
        leaving.publish.as_mut().map_or(&mut leaving.nothing, |it| &mut it.name)
    }

    fn publish_remote(&mut self) -> &mut TextEdit {
        let leaving = self.leaving.get_or_insert_default();
        leaving.publish.as_mut().map_or(&mut leaving.nothing, |it| &mut it.remote)
    }

    fn send_publish(&mut self) {
        let since = (self.clock)();
        let (Some(thread), Some(link), Some(leaving)) = (self.spot(), &self.link, &mut self.leaving) else {
            return;
        };
        let Some(publishing) = leaving.publish.as_mut().filter(|it| it.is_ready()) else { return };
        let Some(host) = publishing.host().cloned() else { return };
        let remote = Some(publishing.remote.text.trim()).filter(|it| !it.is_empty()).unwrap_or(REMOTE);
        let what = Publish {
            host,
            repository: publishing.name.text.trim().to_owned(),
            private: !publishing.public,
            remote: remote.to_owned(),
            ssh: !publishing.https,
        };
        link.publish(thread, what);
        (publishing.since, publishing.problem) = (Some(since), None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host(kind: HostKind, account: Option<&str>) -> ForgeHost {
        ForgeHost { kind, name: "server".into(), account: account.map(str::to_owned) }
    }

    #[test]
    fn the_first_server_with_a_sign_in_is_chosen_and_names_the_owner() {
        let mut publishing = Publishing::default();
        publishing.know(vec![
            host(HostKind::Github, None),
            host(HostKind::Gitlab, Some("anna")),
            host(HostKind::Bitbucket, Some("Anna B")),
        ]);
        let kinds: Vec<_> = publishing.hosts.iter().flatten().map(|it| it.kind).collect();
        assert_eq!(kinds, [HostKind::Bitbucket, HostKind::Gitlab, HostKind::Github]);
        assert_eq!((publishing.chosen, publishing.name.text.as_str()), (Some(HostKind::Bitbucket), ""));
        publishing.choose(HostKind::Gitlab);
        assert_eq!(publishing.name.text, "anna/");
        assert!(!publishing.is_ready());
        publishing.name = TextEdit::new("anna/app");
        assert!(publishing.is_ready());
        publishing.choose(HostKind::Github);
        assert!(!publishing.is_ready(), "nobody is signed in there");
    }

    #[test]
    fn a_name_has_as_many_parts_as_its_server_wants() {
        let ready = |kind, name: &str| {
            let mut publishing = Publishing::default();
            publishing.know(vec![host(kind, Some("anna@work.org"))]);
            assert_eq!(publishing.name.text, "");
            publishing.name = TextEdit::new(name);
            publishing.is_ready()
        };
        assert!(ready(HostKind::Azure, "work/My App/app"));
        assert!(!ready(HostKind::Azure, "tools/app") && !ready(HostKind::Azure, "work//app"));
        assert!(ready(HostKind::Gitlab, "group/part/app") && ready(HostKind::Github, "anna/app"));
        assert!(!ready(HostKind::Github, "app") && !ready(HostKind::Github, "anna/my app"));
    }

    #[test]
    fn a_name_that_was_written_stays() {
        let mut publishing = Publishing { name: TextEdit::new("team/app"), ..Publishing::default() };
        publishing.know(vec![host(HostKind::Gitlab, Some("anna"))]);
        assert_eq!(publishing.name.text, "team/app");
    }
}
