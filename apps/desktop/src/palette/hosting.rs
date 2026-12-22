//! A new project can get a private repository on a server right away.

use crucible_kit::Texts;
use crucible_proto::{Failure, ForgeHost, HostKind, ProjectId, Publish, Published};
use crucible_theme::icons;

use super::items::{End, Item, Sign};
use super::{Palette, View};
use crate::app::App;
use crate::making::{Kind, name_of};
use crate::publish::REMOTE;
use crate::reason;
use crate::toasts::Tone;

/// Who a repository belongs to where the account says it. Elsewhere it needs more than a name.
fn owner(host: &ForgeHost) -> Option<&str> {
    let known = matches!(host.kind, HostKind::Github | HostKind::Gitlab | HostKind::Forgejo);
    let account = host.account.as_deref().filter(|_| known)?;
    (!account.is_empty() && !account.contains([' ', '@', '/'])).then_some(account)
}

fn repository(owner: &str, name: &str) -> String {
    // Servers take no spaces.
    format!("{owner}/{}", name.split_whitespace().collect::<Vec<_>>().join("-"))
}

impl Palette {
    /// What is made on a server together with the project, if anything is.
    pub fn hosted(&self) -> Option<Publish> {
        let host = self.adding.hosts.iter().find(|it| Some(it.kind) == self.adding.on)?;
        let name = name_of(Kind::Empty, &self.search.text)?;
        Some(Publish {
            repository: repository(owner(host)?, &name),
            host: host.clone(),
            private: true,
            remote: REMOTE.to_owned(),
            ssh: true,
        })
    }
}

/// One line for each server somebody is signed in to. At most one of them is chosen.
pub fn servers(app: &App, texts: &Texts) -> Vec<Item> {
    let Some(palette) = &app.palette else { return Vec::new() };
    let name = name_of(Kind::Empty, &palette.search.text);
    let hosts = palette.adding.hosts.iter().filter_map(|it| Some((it.kind, owner(it)?)));
    let lines = hosts.map(|(kind, owner)| {
        let chosen = palette.adding.on == Some(kind);
        let title = texts.create_private_on.replacen("{}", kind.name(), 1);
        let mut item = Item::stay(format!("private-{kind:?}"), &icons::LINK, title, move |app, _| {
            if let Some(palette) = &mut app.palette {
                palette.adding.on = (!chosen).then_some(kind);
            }
        });
        item.sign = Sign::Host(kind);
        let about = name.as_ref().map_or_else(|| owner.to_owned(), |it| repository(owner, it));
        item.about(about).end(End::Tick(chosen))
    });
    lines.collect()
}

impl App {
    /// Asks which servers there are, once the name of a new project is written.
    pub(super) fn look_at_hosts(&self) {
        if let Some(link) = self.link.as_ref().filter(|_| self.names_project()) {
            link.forge_hosts(None);
        }
    }

    fn names_project(&self) -> bool {
        self.palette.as_ref().is_some_and(|it| it.view() == Some(View::Name))
    }

    /// Whether the palette waited for them.
    pub fn hosts_for_project(&mut self, hosts: &[ForgeHost]) -> bool {
        if !self.names_project() {
            return false;
        }
        let offered = hosts.iter().filter(|it| self.state.repos.offers(it.kind)).cloned().collect();
        if let Some(palette) = &mut self.palette {
            palette.adding.hosts = offered;
        }
        true
    }

    /// The folder is there, so what was wished for it can be made on the server.
    pub fn host_project(&mut self, project: ProjectId) {
        if let (Some(publish), Some(link)) = (self.hosting.remove(&project), &self.link) {
            link.publish_project(project, publish);
        }
    }

    pub fn project_hosted(&mut self, kind: HostKind, result: Result<Published, Failure>) {
        let (texts, host) = (self.spoken(), kind.name());
        let (title, about, tone) = match result {
            Ok(Published { name, problem: None, .. }) => (texts.published_to, name, Tone::Good),
            Ok(Published { name, problem: Some(problem), .. }) => {
                (texts.published_to, format!("{name}. {}", reason::said(&problem, texts)), Tone::Warning)
            }
            Err(problem) => {
                let why = reason::said(&problem, texts);
                (texts.not_published_to, format!("{why} {}", texts.publish_by_hand), Tone::Warning)
            }
        };
        self.say(title.replacen("{}", host, 1), Some(about), tone);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_account_with_a_plain_name_owns_a_repository() {
        let host = |kind, account: Option<&str>| ForgeHost {
            kind,
            name: "server".into(),
            account: account.map(str::to_owned),
        };
        assert_eq!(owner(&host(HostKind::Github, Some("anna"))), Some("anna"));
        for (kind, account) in [
            (HostKind::Github, None),
            (HostKind::Gitlab, Some("")),
            (HostKind::Forgejo, Some("anna@work.org")),
            (HostKind::Bitbucket, Some("anna")),
            (HostKind::Azure, Some("anna")),
        ] {
            assert_eq!(owner(&host(kind, account)), None, "{kind:?} {account:?}");
        }
        assert_eq!(repository("anna", "my  new app"), "anna/my-new-app");
    }
}
