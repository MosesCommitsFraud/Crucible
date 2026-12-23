//! Whether the user paused the messages between agents, and the messages that wait meanwhile.

use std::path::PathBuf;

use crucible_client::Profile;
use crucible_proto::{Failure, FailureKind, ThreadId};
use serde::{Deserialize, Serialize};

const FILE: &str = "agents-paused.json";

#[derive(Default, Serialize, Deserialize)]
struct Kept {
    paused: bool,
    held: Vec<Held>,
}

/// A message from one agent to another, already marked as from an agent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Held {
    pub from: ThreadId,
    pub to: ThreadId,
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<crucible_proto::Attachment>,
}

#[derive(Default)]
pub struct Quiet {
    path: Option<PathBuf>,
    kept: Kept,
}

impl Quiet {
    /// What was kept. A file that cannot be read counts as not paused.
    pub fn open(profile: &Profile) -> Self {
        let path = profile.data().join(FILE);
        let kept =
            std::fs::read(&path).ok().and_then(|it| serde_json::from_slice(&it).ok()).unwrap_or_default();
        Self { path: Some(path), kept }
    }

    pub fn paused(&self) -> bool {
        self.kept.paused
    }

    pub fn held(&self) -> usize {
        self.kept.held.len()
    }

    pub fn hold(&mut self, held: Held) -> Result<(), Failure> {
        self.kept.held.push(held);
        self.save()
    }

    /// Going on gives back what waited, oldest first.
    pub fn pause(&mut self, paused: bool) -> Result<Vec<Held>, Failure> {
        self.kept.paused = paused;
        let free = if paused { Vec::new() } else { std::mem::take(&mut self.kept.held) };
        self.save()?;
        Ok(free)
    }

    fn save(&self) -> Result<(), Failure> {
        let Some(path) = &self.path else { return Ok(()) };
        let failed = |error: String| Failure::new(FailureKind::Internal, error);
        let bytes = serde_json::to_vec_pretty(&self.kept).map_err(|error| failed(error.to_string()))?;
        std::fs::write(path, bytes).map_err(|error| failed(error.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_waits_goes_out_once_and_in_order() {
        let mut quiet = Quiet::default();
        assert!(!quiet.paused());
        assert_eq!(quiet.pause(true).unwrap(), []);
        let (a, b) = (ThreadId::new(), ThreadId::new());
        quiet.hold(Held { from: a, to: b, text: "one".into(), files: Vec::new() }).unwrap();
        quiet.hold(Held { from: b, to: a, text: "two".into(), files: Vec::new() }).unwrap();
        assert_eq!(quiet.held(), 2);
        let free = quiet.pause(false).unwrap();
        assert_eq!(free.iter().map(|it| it.text.as_str()).collect::<Vec<_>>(), ["one", "two"]);
        assert_eq!((quiet.paused(), quiet.held()), (false, 0));
        assert_eq!(quiet.pause(false).unwrap(), []);
    }
}
