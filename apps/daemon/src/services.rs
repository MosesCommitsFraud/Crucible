//! The user's tokens for services that no program signs in to. They stay here: a window only learns whose they are.

use std::path::PathBuf;

use crucible_client::Profile;
use crucible_proto::{Failure, FailureKind, Reason, Service, ServiceKey, SignedIn};
use serde::{Deserialize, Serialize};

const FILE: &str = "services.json";

pub enum Change {
    /// With what the service calls its owner. Takes the place of the one from before.
    Keep(ServiceKey, String),
    /// By its id, which is empty for the first.
    Forget(Service, String),
}

#[derive(Clone, Serialize, Deserialize)]
struct Kept {
    #[serde(flatten)]
    key: ServiceKey,
    #[serde(default)]
    name: String,
}

#[derive(Default)]
pub struct Services {
    path: Option<PathBuf>,
    all: Vec<Kept>,
}

impl Services {
    pub fn open(profile: &Profile) -> Self {
        let path = profile.data().join(FILE);
        let all: Vec<Kept> = crate::private::read(&path)
            .ok()
            .and_then(|it| serde_json::from_slice(&it).ok())
            .unwrap_or_default();
        let services = Self { path: Some(path), all };
        services.tell();
        services
    }

    pub fn all(&self) -> Vec<SignedIn> {
        self.all.iter().map(signed_in).collect()
    }

    pub fn change(&mut self, change: Change) -> Result<(), Failure> {
        let mut all = self.all.clone();
        let place = |all: &[Kept], service, id: &str| {
            all.iter().position(|it| it.key.service == service && it.key.id == id)
        };
        match change {
            Change::Keep(key, name) => match place(&all, key.service, &key.id) {
                Some(at) => all[at] = Kept { key, name },
                None => all.push(Kept { key, name }),
            },
            Change::Forget(service, id) => {
                if let Some(at) = place(&all, service, &id) {
                    all.remove(at);
                }
            }
        }
        self.write(&all).map_err(|error| Failure::new(FailureKind::Internal, error.to_string()))?;
        self.all = all;
        self.tell();
        Ok(())
    }

    fn tell(&self) {
        crucible_forge::know(self.all.iter().map(|it| it.key.clone()).collect());
    }

    fn write(&self, all: &[Kept]) -> std::io::Result<()> {
        let Some(path) = &self.path else { return Ok(()) };
        crate::private::write(path, &serde_json::to_vec_pretty(all)?)
    }
}

fn signed_in(kept: &Kept) -> SignedIn {
    let Kept { key, name } = kept;
    SignedIn { service: key.service, id: key.id.clone(), site: key.site.clone(), name: name.clone() }
}

/// The name of a server as `gh` has it, however it was written.
fn server(site: &str) -> Option<String> {
    let site = site.trim().to_lowercase();
    let site = site.split_once("://").map_or(site.as_str(), |it| it.1).trim_end_matches('/');
    let fine = |it: u8| it.is_ascii_alphanumeric() || b".-:".contains(&it);
    (site.starts_with(|it: char| it.is_ascii_alphanumeric()) && site.bytes().all(fine))
        .then(|| site.to_owned())
}

/// A token as it was pasted, without what would end up as a line of its own in the request.
pub fn checked(key: ServiceKey) -> Result<ServiceKey, Failure> {
    let (user, token) = (key.user.trim(), key.token.trim());
    let site = match key.service {
        Service::Jira => crucible_forge::site(&key.site).ok_or(Reason::NoJiraSite)?,
        Service::Github => server(&key.site).ok_or(Reason::NoHost)?,
        _ => String::new(),
    };
    let id = if key.service == Service::Github { site.clone() } else { key.id };
    let fine = |it: &str| it.bytes().all(|it| it.is_ascii_graphic());
    if token.is_empty() || !fine(token) || !fine(user) || user.contains(':') {
        return Err(Reason::BadToken.into());
    }
    Ok(ServiceKey { service: key.service, id, site, user: user.to_owned(), token: token.to_owned() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(user: &str, token: &str) -> ServiceKey {
        ServiceKey {
            service: Service::Bitbucket,
            id: String::new(),
            site: String::new(),
            user: user.into(),
            token: token.into(),
        }
    }

    #[test]
    fn tokens_are_kept_and_a_window_learns_only_whose_they_are() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(FILE);
        let mut services = Services { path: Some(path.clone()), all: Vec::new() };
        services.change(Change::Keep(key("a@b.org", "one"), "Anna".into())).unwrap();
        services.change(Change::Keep(key("", "two"), String::new())).unwrap();
        let all = services.all();
        assert_eq!((all.len(), all[0].service, all[0].name.as_str()), (1, Service::Bitbucket, ""));
        let kept: Vec<Kept> = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!((kept.len(), &kept[0].key), (1, &key("", "two")));
        // Another account of the same service stands beside it.
        services
            .change(Change::Keep(ServiceKey { id: "2".into(), ..key("", "three") }, "Ben".into()))
            .unwrap();
        assert_eq!(services.all().iter().map(|it| it.id.as_str()).collect::<Vec<_>>(), ["", "2"]);
        services.change(Change::Forget(Service::Bitbucket, String::new())).unwrap();
        assert_eq!(services.all().iter().map(|it| it.name.as_str()).collect::<Vec<_>>(), ["Ben"]);
        services.change(Change::Forget(Service::Bitbucket, "2".into())).unwrap();
        assert!(services.all().is_empty());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "[]");
    }

    #[test]
    fn a_token_is_taken_as_it_was_pasted_but_never_with_a_line_of_its_own() {
        assert_eq!(checked(key(" a@b.org ", " t0k\n")).unwrap(), key("a@b.org", "t0k"));
        for (user, token) in [("", ""), ("", "a\r\nHost: x"), ("a:b", "t"), ("a b", "t")] {
            assert_eq!(
                checked(key(user, token)).unwrap_err().reason,
                Some(Reason::BadToken),
                "{user} {token}"
            );
        }
        let jira =
            |site: &str| ServiceKey { service: Service::Jira, site: site.into(), ..key("a@b.org", "t") };
        assert_eq!(checked(jira("acme")).unwrap().site, "https://acme.atlassian.net");
        let github = |site: &str| ServiceKey { service: Service::Github, site: site.into(), ..key("", "t") };
        let kept = checked(github(" https://Work.GHE.com/ ")).unwrap();
        assert_eq!((kept.id.as_str(), kept.site.as_str()), ("work.ghe.com", "work.ghe.com"));
        for site in ["", "a b", "--jq", "github.com/anna"] {
            assert_eq!(checked(github(site)).unwrap_err().reason, Some(Reason::NoHost), "{site}");
        }
        assert_eq!(checked(jira("http://acme.org")).unwrap_err().reason, Some(Reason::NoJiraSite));
    }
}
