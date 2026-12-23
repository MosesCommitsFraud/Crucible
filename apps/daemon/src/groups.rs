//! The groups of Crucible's own tools that the user switched off. Agents do not see them, and the daemon refuses
//! them also to a session that still knows them.

use std::collections::BTreeSet;
use std::path::PathBuf;

use crucible_client::Profile;
use crucible_proto::{Failure, FailureKind};

const FILE: &str = "tool-groups-off.json";
/// The groups that are off until the user switches them on.
const ON_FILE: &str = "tool-groups-on.json";

#[derive(Default)]
pub struct Groups {
    path: Option<PathBuf>,
    off: BTreeSet<String>,
    on: BTreeSet<String>,
}

impl Groups {
    /// What was kept. A file that cannot be read counts as all on.
    pub fn open(profile: &Profile) -> Self {
        let path = profile.data().join(FILE);
        let read = |path: &std::path::Path| {
            std::fs::read(path).ok().and_then(|it| serde_json::from_slice(&it).ok()).unwrap_or_default()
        };
        let (off, on) = (read(&path), read(&profile.data().join(ON_FILE)));
        Self { path: Some(path), off, on }
    }

    /// Sorted.
    pub fn off(&self) -> Vec<String> {
        let unasked =
            crate::own::OPT_IN.iter().filter(|it| !self.on.contains(**it)).map(|it| (*it).to_owned());
        let all: BTreeSet<String> = self.off.iter().cloned().chain(unasked).collect();
        all.into_iter().collect()
    }

    pub fn switch(&mut self, group: &str, on: bool) -> Result<(), Failure> {
        if !crate::own::GROUPS.contains(&group) {
            return Err(Failure::new(FailureKind::Invalid, format!("there is no group {group}")));
        }
        let opt_in = crate::own::OPT_IN.contains(&group);
        match (opt_in, on) {
            (true, true) => self.on.insert(group.to_owned()),
            (true, false) => self.on.remove(group),
            (false, true) => self.off.remove(group),
            (false, false) => self.off.insert(group.to_owned()),
        };
        let Some(path) = &self.path else { return Ok(()) };
        let failed = |error: String| Failure::new(FailureKind::Internal, error);
        let (path, kept) =
            if opt_in { (path.with_file_name(ON_FILE), &self.on) } else { (path.clone(), &self.off) };
        let bytes = serde_json::to_vec_pretty(kept).map_err(|error| failed(error.to_string()))?;
        std::fs::write(path, bytes).map_err(|error| failed(error.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_groups_are_switched() {
        let mut groups = Groups::default();
        assert_eq!(
            groups.off(),
            ["browser", "browser-logins", "forge-write", "mcp-control", "model-control", "vm-control"]
        );
        groups.switch("models", false).unwrap();
        groups.switch("agents", false).unwrap();
        assert_eq!(
            groups.off(),
            [
                "agents",
                "browser",
                "browser-logins",
                "forge-write",
                "mcp-control",
                "model-control",
                "models",
                "vm-control"
            ]
        );
        groups.switch("agents", true).unwrap();
        assert_eq!(
            groups.off(),
            [
                "browser",
                "browser-logins",
                "forge-write",
                "mcp-control",
                "model-control",
                "models",
                "vm-control"
            ]
        );
        assert!(groups.switch("everything", false).is_err());
    }

    #[test]
    fn a_group_that_changes_the_computer_is_off_until_switched_on() {
        let dir = tempfile::tempdir().unwrap();
        let profile = Profile::new(dir.path());
        let mut groups = Groups::open(&profile);
        assert!(groups.off().contains(&"model-control".to_owned()));
        groups.switch("model-control", true).unwrap();
        groups.switch("browser", true).unwrap();
        groups.switch("browser-logins", true).unwrap();
        groups.switch("forge-write", true).unwrap();
        groups.switch("vm-control", true).unwrap();
        groups.switch("mcp-control", true).unwrap();
        assert!(Groups::open(&profile).off().is_empty());
    }
}
