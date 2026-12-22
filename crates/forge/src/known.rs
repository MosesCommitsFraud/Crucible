//! Which kind of server a host is.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use crate::forgejo::{self, SignIn};
use crate::gitlab;
use crate::remote::Remote;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Azure,
    Bitbucket,
    GitLab,
    Forgejo,
}

/// A sign-in that was just made should count soon.
const HOLDS: Duration = Duration::from_secs(60);

type Asked = HashMap<String, (Instant, Option<Kind>)>;

pub fn is_github(name: &str) -> bool {
    name == "github.com" || name.ends_with(".ghe.com")
}

/// By its name, or else by which program is signed in there.
pub async fn kind(remote: &Remote) -> Option<Kind> {
    let name = remote.name();
    if is_github(name) {
        return None;
    }
    if let Some(kind) = by_name(name) {
        return Some(kind);
    }
    static ASKED: OnceLock<Mutex<Asked>> = OnceLock::new();
    let asked = ASKED.get_or_init(Mutex::default);
    let held = asked.lock().unwrap_or_else(PoisonError::into_inner).get(&remote.host).copied();
    if let Some((_, kind)) = held.filter(|it| it.0.elapsed() < HOLDS) {
        return kind;
    }
    let (gitlab, forgejo) = tokio::join!(gitlab::signed_in(&remote.host), forgejo::sign_in(remote));
    let kind = if gitlab { Some(Kind::GitLab) } else { forgejo.map(|_: SignIn| Kind::Forgejo) };
    asked.lock().unwrap_or_else(PoisonError::into_inner).insert(remote.host.clone(), (Instant::now(), kind));
    kind
}

fn by_name(name: &str) -> Option<Kind> {
    let part = |wanted: &str| name.split('.').any(|it| it == wanted);
    if ["dev.azure.com", "ssh.dev.azure.com"].contains(&name) || name.ends_with(".visualstudio.com") {
        Some(Kind::Azure)
    } else if name == "bitbucket.org" {
        Some(Kind::Bitbucket)
    } else if part("gitlab") {
        Some(Kind::GitLab)
    } else if part("codeberg") || part("forgejo") || part("gitea") {
        Some(Kind::Forgejo)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn github_is_known_by_its_name() {
        assert!(is_github("github.com") && is_github("work.ghe.com"));
        assert!(!is_github("gitlab.com") && !is_github("notgithub.com"));
    }

    #[test]
    fn a_server_is_known_by_its_name() {
        for host in ["gitlab.com", "gitlab.work.org", "code.gitlab.work.org"] {
            assert_eq!(by_name(host), Some(Kind::GitLab), "{host}");
        }
        for host in ["codeberg.org", "gitea.com", "forgejo.work.org"] {
            assert_eq!(by_name(host), Some(Kind::Forgejo), "{host}");
        }
        for host in ["dev.azure.com", "ssh.dev.azure.com", "vs-ssh.visualstudio.com", "work.visualstudio.com"]
        {
            assert_eq!(by_name(host), Some(Kind::Azure), "{host}");
        }
        assert_eq!(by_name("bitbucket.org"), Some(Kind::Bitbucket));
        for host in ["notgitlab.org", "dev.azure.com.evil.org"] {
            assert_eq!(by_name(host), None, "{host}");
        }
    }
}
