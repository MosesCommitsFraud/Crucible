//! Whether the user paused the messages between agents, and the messages that wait meanwhile.

use std::path::PathBuf;

use crucible_client::Profile;
use crucible_proto::{Failure, FailureKind, ThreadId};
use serde::{Deserialize, Serialize};

const FILE: &str = "agents-paused.json";

#[derive(Clone, Default, Serialize, Deserialize)]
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
        let kept = crate::private::load(&path).unwrap_or_default();
        Self { path: Some(path), kept }
    }

    pub fn paused(&self) -> bool {
        self.kept.paused
    }

    pub fn held(&self) -> usize {
        self.kept.held.len()
    }

    pub fn hold(&mut self, held: Held) -> Result<(), Failure> {
        let mut kept = self.kept.clone();
        kept.held.push(held);
        self.keep(kept)
    }

    /// Going on gives back what waited, oldest first.
    pub fn pause(&mut self, paused: bool) -> Result<Vec<Held>, Failure> {
        let mut kept = self.kept.clone();
        kept.paused = paused;
        let free = if paused { Vec::new() } else { std::mem::take(&mut kept.held) };
        self.keep(kept)?;
        Ok(free)
    }

    /// Nothing changes that could not be written down, so that no message gets lost.
    fn keep(&mut self, kept: Kept) -> Result<(), Failure> {
        if let Some(path) = &self.path {
            let failed = |error: String| Failure::new(FailureKind::Internal, error);
            let bytes = serde_json::to_vec_pretty(&kept).map_err(|error| failed(error.to_string()))?;
            crate::private::write(path, &bytes).map_err(|error| failed(error.to_string()))?;
        }
        self.kept = kept;
        Ok(())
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

    #[test]
    fn what_waits_still_waits_if_it_could_not_be_written_down() {
        let dir = tempfile::tempdir().unwrap();
        let mut quiet = Quiet::open(&Profile::new(dir.path().join("data")));
        assert!(quiet.pause(true).is_err() && !quiet.paused());
        std::fs::create_dir(dir.path().join("data")).unwrap();
        quiet.pause(true).unwrap();
        let held = Held { from: ThreadId::new(), to: ThreadId::new(), text: "one".into(), files: Vec::new() };
        quiet.hold(held.clone()).unwrap();
        std::fs::remove_dir_all(dir.path().join("data")).unwrap();
        assert!(quiet.pause(false).is_err());
        std::fs::create_dir(dir.path().join("data")).unwrap();
        assert_eq!(quiet.pause(false).unwrap(), [held]);
    }
}
