//! The user's tokens for services whose programs bring no sign-in. The daemon keeps them and tells this crate.

use std::sync::{PoisonError, RwLock};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use crucible_proto::{Failure, Service, ServiceKey};

use crate::{bitbucket, jira, linear};

static KNOWN: RwLock<Vec<ServiceKey>> = RwLock::new(Vec::new());

/// From now on these are the ones.
pub fn know(keys: Vec<ServiceKey>) {
    *KNOWN.write().unwrap_or_else(PoisonError::into_inner) = keys;
}

pub fn key(service: Service) -> Option<ServiceKey> {
    let known = KNOWN.read().unwrap_or_else(PoisonError::into_inner);
    known.iter().find(|it| it.service == service).cloned()
}

/// Asks the service whose key it is. Empty if it does not say.
pub async fn owner(key: &ServiceKey) -> Result<String, Failure> {
    match key.service {
        Service::Bitbucket => bitbucket::owner(key).await,
        Service::Linear => linear::owner(key).await,
        Service::Jira => jira::owner(key).await,
    }
}

/// The header that says who asks. A token of a person goes with their address, one of a repository alone.
pub fn header(key: &ServiceKey) -> String {
    if key.user.is_empty() {
        format!("Authorization: Bearer {}", key.token)
    } else {
        format!("Authorization: Basic {}", STANDARD.encode(format!("{}:{}", key.user, key.token)))
    }
}
