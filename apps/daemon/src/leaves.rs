//! Crucible's own tools that agents may use in a project without asking again. It is looked up with every call, so
//! that taking one back counts at once.

use std::path::PathBuf;

use crucible_client::Profile;
use crucible_proto::{Failure, FailureKind, ToolLeave};

const FILE: &str = "tool-leaves.json";

pub struct Leaves {
    path: PathBuf,
    given: Vec<ToolLeave>,
}

impl Leaves {
    /// A file that cannot be read gives no leave.
    pub fn open(profile: &Profile) -> Self {
        let path = profile.data().join(FILE);
        let given = std::fs::read(&path).ok().and_then(|it| serde_json::from_slice(&it).ok());
        Self { path, given: given.unwrap_or_default() }
    }

    pub fn has(&self, leave: &ToolLeave) -> bool {
        self.given.contains(leave)
    }

    pub fn all(&self) -> &[ToolLeave] {
        &self.given
    }

    pub fn give(&mut self, leave: ToolLeave) -> Result<(), Failure> {
        if self.has(&leave) {
            return Ok(());
        }
        let given = self.given.iter().cloned().chain([leave]).collect();
        self.keep(given)
    }

    pub fn revoke(&mut self, leaves: &[ToolLeave]) -> Result<(), Failure> {
        let given = self.given.iter().filter(|it| !leaves.contains(it)).cloned().collect();
        self.keep(given)
    }

    /// Nothing counts that could not be written down.
    fn keep(&mut self, given: Vec<ToolLeave>) -> Result<(), Failure> {
        let failed = |error: String| Failure::new(FailureKind::Internal, error);
        let bytes = serde_json::to_vec_pretty(&given).map_err(|error| failed(error.to_string()))?;
        std::fs::write(&self.path, bytes).map_err(|error| failed(error.to_string()))?;
        self.given = given;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crucible_proto::ProjectId;

    use super::*;

    #[test]
    fn leave_is_for_one_tool_of_one_project_and_account() {
        let dir = tempfile::tempdir().unwrap();
        let profile = Profile::new(dir.path());
        std::fs::create_dir_all(profile.data()).unwrap();
        let mut leaves = Leaves::open(&profile);
        let leave = |project, account: &str, tool: &str| ToolLeave {
            project,
            account: account.into(),
            tool: tool.into(),
        };
        let (here, there) = (ProjectId::new(), ProjectId::new());
        leaves.give(leave(here, "codex", "start_thread")).unwrap();
        leaves.give(leave(here, "codex", "start_thread")).unwrap();
        leaves.give(leave(here, "codex", "stop_thread")).unwrap();
        let mut leaves = Leaves::open(&profile);
        assert_eq!(leaves.all().len(), 2);
        assert!(leaves.has(&leave(here, "codex", "start_thread")));
        assert!(!leaves.has(&leave(there, "codex", "start_thread")));
        assert!(!leaves.has(&leave(here, "codex-2", "start_thread")));
        leaves.revoke(&[leave(here, "codex", "start_thread")]).unwrap();
        assert!(!Leaves::open(&profile).has(&leave(here, "codex", "start_thread")));
        assert!(leaves.has(&leave(here, "codex", "stop_thread")));
    }
}
