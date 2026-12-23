//! The user's own tokens for servers of GitHub. The daemon keeps them and tells this crate.

use std::sync::{PoisonError, RwLock};

use crucible_proto::HostKey;

static KNOWN: RwLock<Vec<HostKey>> = RwLock::new(Vec::new());

/// From now on these are the ones.
pub fn know(keys: Vec<HostKey>) {
    *KNOWN.write().unwrap_or_else(PoisonError::into_inner) = keys;
}

/// The user's token for a server of GitHub.
pub fn token(host: &str) -> Option<String> {
    let known = KNOWN.read().unwrap_or_else(PoisonError::into_inner);
    known.iter().find(|it| it.host == host).map(|it| it.token.clone())
}

pub fn any_token() -> bool {
    !KNOWN.read().unwrap_or_else(PoisonError::into_inner).is_empty()
}
