//! Which kind of server a host is.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use crate::gitlab;
use crate::remote::Remote;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    GitLab,
}

/// A sign-in that was just made should count soon.
const HOLDS: Duration = Duration::from_secs(60);

type Asked = HashMap<String, (Instant, Option<Kind>)>;

/// By its name, or else by which program is signed in there.
pub async fn kind(remote: &Remote) -> Option<Kind> {
    let name = remote.name();
    if name == "github.com" || name.ends_with(".ghe.com") {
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
    let kind = gitlab::signed_in(&remote.host).await.then_some(Kind::GitLab);
    asked.lock().unwrap_or_else(PoisonError::into_inner).insert(remote.host.clone(), (Instant::now(), kind));
    kind
}

fn by_name(name: &str) -> Option<Kind> {
    name.split('.').any(|it| it == "gitlab").then_some(Kind::GitLab)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_is_known_by_its_name() {
        for host in ["gitlab.com", "gitlab.work.org", "code.gitlab.work.org"] {
            assert_eq!(by_name(host), Some(Kind::GitLab), "{host}");
        }
        assert_eq!(by_name("notgitlab.org"), None);
    }
}
