//! The groups of Crucible's own tools that the user switched off. Agents do not see them, and the daemon refuses
//! them also to a session that still knows them.

use std::collections::BTreeSet;
use std::path::PathBuf;

use crucible_client::Profile;
use crucible_proto::{Failure, FailureKind};

const FILE: &str = "tool-groups-off.json";

#[derive(Default)]
pub struct Groups {
    path: Option<PathBuf>,
    off: BTreeSet<String>,
}

impl Groups {
    /// What was kept. A file that cannot be read counts as all on.
    pub fn open(profile: &Profile) -> Self {
        let path = profile.data().join(FILE);
        let off =
            std::fs::read(&path).ok().and_then(|it| serde_json::from_slice(&it).ok()).unwrap_or_default();
        Self { path: Some(path), off }
    }

    /// Sorted.
    pub fn off(&self) -> Vec<String> {
        self.off.iter().cloned().collect()
    }

    pub fn switch(&mut self, group: &str, on: bool) -> Result<(), Failure> {
        if !crate::own::GROUPS.contains(&group) {
            return Err(Failure::new(FailureKind::Invalid, format!("there is no group {group}")));
        }
        if on {
            self.off.remove(group);
        } else {
            self.off.insert(group.to_owned());
        }
        let Some(path) = &self.path else { return Ok(()) };
        let failed = |error: String| Failure::new(FailureKind::Internal, error);
        let bytes = serde_json::to_vec_pretty(&self.off).map_err(|error| failed(error.to_string()))?;
        std::fs::write(path, bytes).map_err(|error| failed(error.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_groups_are_switched() {
        let mut groups = Groups::default();
        groups.switch("models", false).unwrap();
        groups.switch("agents", false).unwrap();
        assert_eq!(groups.off(), ["agents", "models"]);
        groups.switch("agents", true).unwrap();
        assert_eq!(groups.off(), ["models"]);
        assert!(groups.switch("everything", false).is_err());
    }
}
