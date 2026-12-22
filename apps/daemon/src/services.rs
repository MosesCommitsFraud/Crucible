//! The user's tokens for services that no program signs in to. They stay here: a window only learns whose they are.

use std::io::Write;
use std::path::PathBuf;

use crucible_client::Profile;
use crucible_proto::{Failure, FailureKind, Reason, Service, ServiceKey, SignedIn};
use serde::{Deserialize, Serialize};

const FILE: &str = "services.json";

pub enum Change {
    /// With what the service calls its owner. Takes the place of the one from before.
    Keep(ServiceKey, String),
    Forget(Service),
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
        let all: Vec<Kept> =
            std::fs::read(&path).ok().and_then(|it| serde_json::from_slice(&it).ok()).unwrap_or_default();
        let services = Self { path: Some(path), all };
        services.tell();
        services
    }

    pub fn all(&self) -> Vec<SignedIn> {
        self.all.iter().map(|it| SignedIn { service: it.key.service, name: it.name.clone() }).collect()
    }

    pub fn change(&mut self, change: Change) -> Result<(), Failure> {
        let service = match &change {
            Change::Keep(key, _) => key.service,
            Change::Forget(service) => *service,
        };
        let mut all = self.all.clone();
        all.retain(|it| it.key.service != service);
        if let Change::Keep(key, name) = change {
            all.push(Kept { key, name });
        }
        self.write(&all).map_err(|error| Failure::new(FailureKind::Internal, error.to_string()))?;
        self.all = all;
        self.tell();
        Ok(())
    }

    fn tell(&self) {
        crucible_forge::know(self.all.iter().map(|it| it.key.clone()).collect());
    }

    /// Nobody else on this computer may read it.
    fn write(&self, all: &[Kept]) -> std::io::Result<()> {
        let Some(path) = &self.path else { return Ok(()) };
        let new = path.with_extension("new");
        let _ = std::fs::remove_file(&new);
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        options.open(&new)?.write_all(&serde_json::to_vec_pretty(all)?)?;
        std::fs::rename(&new, path)
    }
}

/// A token as it was pasted, without what would end up as a line of its own in the request.
pub fn checked(key: ServiceKey) -> Result<ServiceKey, Failure> {
    let (user, token) = (key.user.trim(), key.token.trim());
    let site = match key.service {
        Service::Jira => crucible_forge::site(&key.site).ok_or(Reason::NoJiraSite)?,
        _ => String::new(),
    };
    let fine = |it: &str| it.bytes().all(|it| it.is_ascii_graphic());
    if token.is_empty() || !fine(token) || !fine(user) || user.contains(':') {
        return Err(Reason::BadToken.into());
    }
    Ok(ServiceKey { service: key.service, site, user: user.to_owned(), token: token.to_owned() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(user: &str, token: &str) -> ServiceKey {
        ServiceKey {
            service: Service::Bitbucket,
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
        assert_eq!(services.all(), [SignedIn { service: Service::Bitbucket, name: String::new() }]);
        let kept: Vec<Kept> = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!((kept.len(), &kept[0].key), (1, &key("", "two")));
        services.change(Change::Forget(Service::Bitbucket)).unwrap();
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
        assert_eq!(checked(jira("http://acme.org")).unwrap_err().reason, Some(Reason::NoJiraSite));
    }
}
