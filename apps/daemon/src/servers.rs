//! The MCP servers the user switched off, by account. The agents' own settings stay as they are: a session of
//! that account starts with the server's tools left out.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use crucible_client::Profile;
use crucible_proto::{Failure, FailureKind, Server, ServerState};

const FILE: &str = "servers-off.json";

#[derive(Default)]
pub struct Off {
    path: Option<PathBuf>,
    by_account: BTreeMap<String, BTreeSet<String>>,
}

impl Off {
    /// What was kept. A file that cannot be read counts as none switched off.
    pub fn open(profile: &Profile) -> Self {
        let path = profile.data().join(FILE);
        let by_account =
            std::fs::read(&path).ok().and_then(|it| serde_json::from_slice(&it).ok()).unwrap_or_default();
        Self { path: Some(path), by_account }
    }

    /// The names of the account's servers that are off, sorted.
    pub fn of(&self, account: &str) -> Vec<String> {
        self.by_account.get(account).map(|it| it.iter().cloned().collect()).unwrap_or_default()
    }

    pub fn switch(&mut self, account: &str, name: &str, on: bool) -> Result<(), Failure> {
        let names = self.by_account.entry(account.to_owned()).or_default();
        if on {
            names.remove(name);
        } else {
            names.insert(name.to_owned());
        }
        self.by_account.retain(|_, it| !it.is_empty());
        let Some(path) = &self.path else { return Ok(()) };
        serde_json::to_vec_pretty(&self.by_account)
            .map_err(|error| Failure::new(FailureKind::Internal, error.to_string()))
            .and_then(|it| {
                std::fs::write(path, it)
                    .map_err(|error| Failure::new(FailureKind::Internal, error.to_string()))
            })
    }

    /// Marks what is off, and adds those that the agent no longer names because they are off.
    pub fn mark(&self, account: &str, mut servers: Vec<Server>) -> Vec<Server> {
        let off = self.of(account);
        for server in &mut servers {
            server.switched_off = off.contains(&server.name);
        }
        for name in off {
            if !servers.iter().any(|it| it.name == name) {
                let state = ServerState::Off;
                servers.push(Server { name, state, tools: Vec::new(), problem: None, switched_off: true });
            }
        }
        servers
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_switched_off_stays_off_and_is_marked() {
        let dir = tempfile::tempdir().unwrap();
        let profile = Profile::new(dir.path());
        let mut off = Off::open(&profile);
        off.switch("codex-1", "docs", false).unwrap();
        off.switch("codex-1", "tracker", false).unwrap();
        off.switch("codex-1", "tracker", true).unwrap();
        let again = Off::open(&profile);
        assert_eq!(again.of("codex-1"), ["docs"]);
        assert_eq!(again.of("claude-1"), Vec::<String>::new());
        let ready = Server {
            name: "tracker".into(),
            state: ServerState::Ready,
            tools: Vec::new(),
            problem: None,
            switched_off: false,
        };
        let marked = again.mark("codex-1", vec![ready]);
        let said: Vec<_> = marked.iter().map(|it| (it.name.as_str(), it.switched_off)).collect();
        assert_eq!(said, [("tracker", false), ("docs", true)]);
    }
}
