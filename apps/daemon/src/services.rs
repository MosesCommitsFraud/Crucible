//! The user's tokens for services that no program signs in to. They stay here: a window only learns whose they are.

use std::path::PathBuf;

use crucible_client::Profile;
use crucible_proto::{Failure, FailureKind, Reason, SecretReference, Service, ServiceKey, SignedIn};
use serde::{Deserialize, Serialize};

use crate::secrets::{Known, Secrets};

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

pub struct Services {
    path: PathBuf,
    all: Vec<Kept>,
    secrets: Secrets,
}

impl Services {
    pub fn open(profile: &Profile, secrets: &Secrets) -> Self {
        let path = profile.data().join(FILE);
        let all: Vec<Kept> = crate::private::read(&path)
            .ok()
            .and_then(|it| serde_json::from_slice(&it).ok())
            .unwrap_or_default();
        let services = Self { path, all, secrets: secrets.clone() };
        services.tell();
        services
    }

    pub fn all(&self) -> Vec<SignedIn> {
        self.all.iter().map(signed_in).collect()
    }

    pub fn change(&mut self, change: Change) -> Result<(), Failure> {
        let mut all = self.all.clone();
        let bare = |key: ServiceKey| match &key.token_from {
            Some(_) => ServiceKey { token: String::new(), ..key },
            None => key,
        };
        let place = |all: &[Kept], service, id: &str| {
            all.iter().position(|it| it.key.service == service && it.key.id == id)
        };
        match change {
            // What is read from somewhere is not written down here.
            Change::Keep(key, name) => match place(&all, key.service, &key.id) {
                Some(at) => all[at] = Kept { key: bare(key), name },
                None => all.push(Kept { key: bare(key), name }),
            },
            Change::Forget(service, id) => {
                if let Some(at) = place(&all, service, &id) {
                    all.remove(at);
                }
            }
        }
        self.keep(all)
    }

    /// The tokens that have to be read from somewhere.
    pub fn wanted(&self) -> impl Iterator<Item = &SecretReference> {
        self.all.iter().filter_map(|it| it.key.token_from.as_ref())
    }

    /// Nobody is signed in with what was read from there any more.
    pub fn forget_secrets(&mut self, store: &str) -> Result<(), Failure> {
        let reads = |it: &Kept| it.key.token_from.as_ref().is_some_and(|it| it.store == store);
        if self.all.iter().any(reads) {
            self.keep(self.all.iter().filter(|it| !reads(it)).cloned().collect())?;
        }
        Ok(())
    }

    /// One whose token was not read yet is left out.
    pub fn tell(&self) {
        let known = |it: &Kept| match &it.key.token_from {
            None => Some(it.key.clone()),
            Some(from) => match self.secrets.known(from) {
                Known::Is(token) => Some(ServiceKey { token: token.trim().to_owned(), ..it.key.clone() }),
                Known::Unread | Known::Refused => None,
            },
        };
        crucible_forge::know(self.all.iter().filter_map(known).collect());
    }

    fn keep(&mut self, all: Vec<Kept>) -> Result<(), Failure> {
        self.write(&all).map_err(|error| Failure::new(FailureKind::Internal, error.to_string()))?;
        self.all = all;
        self.tell();
        Ok(())
    }

    fn write(&self, all: &[Kept]) -> std::io::Result<()> {
        crate::private::write(&self.path, &serde_json::to_vec_pretty(all)?)
    }
}

fn signed_in(kept: &Kept) -> SignedIn {
    let Kept { key, name } = kept;
    SignedIn {
        service: key.service,
        id: key.id.clone(),
        site: key.site.clone(),
        name: name.clone(),
        user: key.user.clone(),
        token_from: key.token_from.clone(),
    }
}

/// The name of a server as `gh` has it, however it was written.
fn server(site: &str) -> Option<String> {
    let site = site.trim().to_lowercase();
    let site = site.split_once("://").map_or(site.as_str(), |it| it.1).trim_end_matches('/');
    let fine = |it: u8| it.is_ascii_alphanumeric() || b".-:".contains(&it);
    (site.starts_with(|it: char| it.is_ascii_alphanumeric()) && site.bytes().all(fine))
        .then(|| site.to_owned())
}

/// The same with its token, which may be read from somewhere else.
pub async fn opened(key: ServiceKey, secrets: &Secrets) -> Result<ServiceKey, Failure> {
    let Some(from) = &key.token_from else { return checked(key) };
    // It was changed there if it was refused before, so what was read earlier does not count.
    let token = secrets.check(from).await?;
    checked(ServiceKey { token, ..key })
}

/// A token as it was pasted, without what would end up as a line of its own in the request.
pub fn checked(key: ServiceKey) -> Result<ServiceKey, Failure> {
    let (user, token) = (key.user.trim(), key.token.trim());
    let site = match key.service {
        Service::Jira => crucible_forge::site(&key.site).ok_or(Reason::NoJiraSite)?,
        Service::Github => server(&key.site).ok_or(Reason::NoHost)?,
        _ => String::new(),
    };
    let id = if key.service == Service::Github { site.clone() } else { key.id.clone() };
    let fine = |it: &str| it.bytes().all(|it| it.is_ascii_graphic());
    if token.is_empty() || !fine(token) || !fine(user) || user.contains(':') {
        return Err(Reason::BadToken.into());
    }
    Ok(ServiceKey { id, site, user: user.to_owned(), token: token.to_owned(), ..key })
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
            token_from: None,
        }
    }

    #[test]
    fn tokens_are_kept_and_a_window_learns_only_whose_they_are() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(FILE);
        let (secrets, _) = crate::secrets::tests::stand_in(folder.path());
        let mut services = Services { path: path.clone(), all: Vec::new(), secrets };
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

    #[tokio::test]
    async fn a_token_from_a_password_manager_is_never_written_down() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(FILE);
        let (secrets, _) = crate::secrets::tests::stand_in(folder.path());
        let from = |path: &str| {
            let place = SecretReference { store: "work".into(), path: format!("op://a/b/{path}") };
            ServiceKey { token_from: Some(place), ..key("", "") }
        };
        assert_eq!(opened(from("gone"), &secrets).await.unwrap_err().reason, Some(Reason::NoSecret));
        let read = opened(from("key"), &secrets).await.unwrap();
        assert_eq!(read.token, "s3cret");
        let mut services = Services { path: path.clone(), all: Vec::new(), secrets };
        services.change(Change::Keep(read, "Anna".into())).unwrap();
        assert!(!std::fs::read_to_string(&path).unwrap().contains("s3cret"));
        assert_eq!(services.all()[0].token_from, from("key").token_from);
        assert_eq!(services.wanted().count(), 1);
        // Once the account of the password manager is gone, nobody is signed in with it.
        services.forget_secrets("home").unwrap();
        assert_eq!(services.all().len(), 1);
        services.forget_secrets("work").unwrap();
        assert!(services.all().is_empty());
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
