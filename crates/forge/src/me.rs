//! Who is signed in on a server.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

/// Somebody else may sign in while the daemon runs.
const HOLDS: Duration = Duration::from_secs(300);

/// The name `asked` finds, once in a while. Without a name nothing is said about them.
pub async fn me(host: &str, asked: impl Future<Output = String>) -> String {
    static KNOWN: OnceLock<Mutex<HashMap<String, (Instant, String)>>> = OnceLock::new();
    let known = || KNOWN.get_or_init(Mutex::default).lock().unwrap_or_else(PoisonError::into_inner);
    let held = known().get(host).filter(|it| it.0.elapsed() < HOLDS).map(|it| it.1.clone());
    if let Some(name) = held {
        return name;
    }
    let name = asked.await;
    if !name.is_empty() {
        known().insert(host.to_owned(), (Instant::now(), name.clone()));
    }
    name
}
