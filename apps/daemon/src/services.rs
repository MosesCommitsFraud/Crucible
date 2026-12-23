//! The user's own tokens for servers of GitHub. They stay here: a window only learns whose they are.

use std::path::PathBuf;

use crucible_client::Profile;
use crucible_proto::{Failure, FailureKind, HostKey, Reason, SecretReference, SignedIn};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::secrets::{Known, Secrets};

const FILE: &str = "services.json";

pub enum Change {
    /// With what the server calls its owner. Takes the place of the one from before.
    Keep(HostKey, String),
    /// By its host.
    Forget(String),
}

#[derive(Clone, Serialize, Deserialize)]
struct Kept {
    #[serde(flatten)]
    key: HostKey,
    #[serde(default)]
    name: String,
}

pub struct Services {
    path: PathBuf,
    all: Vec<Kept>,
    secrets: Secrets,
}

/// Those of services that Crucible knew once are left out, and go with the next change.
fn read(file: &[u8]) -> Vec<Kept> {
    let all: Vec<Value> = serde_json::from_slice(file).unwrap_or_default();
    let ours = all.into_iter().filter(|it| it["service"].as_str().is_none_or(|it| it == "github"));
    ours.filter_map(|it| serde_json::from_value(it).ok()).collect()
}

impl Services {
    pub fn open(profile: &Profile, secrets: &Secrets) -> Self {
        let path = profile.data().join(FILE);
        let all = crate::private::read(&path).map(|it| read(&it)).unwrap_or_default();
        let services = Self { path, all, secrets: secrets.clone() };
        services.tell();
        services
    }

    pub fn all(&self) -> Vec<SignedIn> {
        self.all.iter().map(signed_in).collect()
    }

    pub fn change(&mut self, change: Change) -> Result<(), Failure> {
        let mut all = self.all.clone();
        match change {
            Change::Keep(key, name) => {
                // What is read from somewhere is not written down here.
                let token = if key.token_from.is_some() { String::new() } else { key.token };
                let kept = Kept { key: HostKey { token, ..key }, name };
                match all.iter_mut().find(|it| it.key.host == kept.key.host) {
                    Some(it) => *it = kept,
                    None => all.push(kept),
                }
            }
            Change::Forget(host) => all.retain(|it| it.key.host != host),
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
                Known::Is(token) => Some(HostKey { token: token.trim().to_owned(), ..it.key.clone() }),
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
    SignedIn { host: key.host.clone(), name: name.clone(), token_from: key.token_from.clone() }
}

/// The name of a server as `gh` has it, however it was written.
fn server(host: &str) -> Option<String> {
    let host = host.trim().to_lowercase();
    let host = host.split_once("://").map_or(host.as_str(), |it| it.1).trim_end_matches('/');
    let fine = |it: u8| it.is_ascii_alphanumeric() || b".-:".contains(&it);
    (host.starts_with(|it: char| it.is_ascii_alphanumeric()) && host.bytes().all(fine))
        .then(|| host.to_owned())
}

/// The same with its token, which may be read from somewhere else.
pub async fn opened(key: HostKey, secrets: &Secrets) -> Result<HostKey, Failure> {
    let Some(from) = &key.token_from else { return checked(key) };
    // It was changed there if it was refused before, so what was read earlier does not count.
    let token = secrets.check(from).await?;
    checked(HostKey { token, ..key })
}

/// A token as it was pasted, without what would end up as a line of its own in the request.
pub fn checked(key: HostKey) -> Result<HostKey, Failure> {
    let host = server(&key.host).ok_or(Reason::NoHost)?;
    let token = key.token.trim();
    if token.is_empty() || !token.bytes().all(|it| it.is_ascii_graphic()) {
        return Err(Reason::BadToken.into());
    }
    Ok(HostKey { host, token: token.to_owned(), ..key })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(host: &str, token: &str) -> HostKey {
        HostKey { host: host.into(), token: token.into(), token_from: None }
    }

    #[test]
    fn tokens_are_kept_and_a_window_learns_only_whose_they_are() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(FILE);
        let (secrets, _) = crate::secrets::tests::stand_in(folder.path());
        let mut services = Services { path: path.clone(), all: Vec::new(), secrets };
        services.change(Change::Keep(key("github.com", "one"), "Anna".into())).unwrap();
        services.change(Change::Keep(key("github.com", "two"), String::new())).unwrap();
        let all = services.all();
        assert_eq!((all.len(), all[0].host.as_str(), all[0].name.as_str()), (1, "github.com", ""));
        let kept = read(&std::fs::read(&path).unwrap());
        assert_eq!((kept.len(), &kept[0].key), (1, &key("github.com", "two")));
        // One for another server stands beside it.
        services.change(Change::Keep(key("git.work.org", "three"), "Ben".into())).unwrap();
        let hosts = |of: &Services| of.all().into_iter().map(|it| it.host).collect::<Vec<_>>();
        assert_eq!(hosts(&services), ["github.com", "git.work.org"]);
        services.change(Change::Forget("github.com".into())).unwrap();
        assert_eq!(hosts(&services), ["git.work.org"]);
        services.change(Change::Forget("git.work.org".into())).unwrap();
        assert!(services.all().is_empty());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "[]");
    }

    #[test]
    fn what_was_kept_for_a_service_of_before_does_not_harm_the_rest() {
        let file = br#"[{"service":"bitbucket","token":"a","name":"Anna"},
            {"service":"jira","site":"https://acme.atlassian.net","user":"a@b.org","token":"b"},
            {"service":"github","id":"github.com","site":"github.com","user":"","token":"c","name":"Ben"}]"#;
        let kept = read(file);
        assert_eq!(kept.len(), 1);
        assert_eq!((&kept[0].key, kept[0].name.as_str()), (&key("github.com", "c"), "Ben"));
        assert!(read(b"nothing").is_empty());
    }

    #[tokio::test]
    async fn a_token_from_a_password_manager_is_never_written_down() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(FILE);
        let (secrets, _) = crate::secrets::tests::stand_in(folder.path());
        let from = |path: &str| {
            let place = SecretReference { store: "work".into(), path: format!("op://a/b/{path}") };
            HostKey { token_from: Some(place), ..key("github.com", "") }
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
        assert_eq!(checked(key(" https://Work.GHE.com/ ", " t0k\n")).unwrap(), key("work.ghe.com", "t0k"));
        for token in ["", "a\r\nHost: x", "a b"] {
            assert_eq!(
                checked(key("github.com", token)).unwrap_err().reason,
                Some(Reason::BadToken),
                "{token}"
            );
        }
        for host in ["", "a b", "--jq", "github.com/anna"] {
            assert_eq!(checked(key(host, "t")).unwrap_err().reason, Some(Reason::NoHost), "{host}");
        }
    }
}
