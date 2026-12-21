//! What the window remembers from one start to the next: what was typed but not sent, and how the sidebar
//! is arranged. It belongs to this window, so it is kept in a file of its own and not by the daemon.

use std::collections::{BTreeMap, BTreeSet};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use crucible_diff::Comment;
use crucible_files::Edit;
use crucible_proto::{Attachment, ProjectId, ThreadId, Time};
use serde::{Deserialize, Serialize};

use crate::overview::Grouping;
use crate::settings::Settings;
use crate::shortcuts::Shortcuts;
use crate::themes::Written;

const FILE: &str = "window.json";
/// How long something typed may stay unsaved.
const PACE: Time = 1000;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    /// For a new thread.
    pub draft: String,
    pub drafts: BTreeMap<ThreadId, String>,
    pub attached: Vec<Attachment>,
    pub attached_to: BTreeMap<ThreadId, Vec<Attachment>>,
    pub grouping: Grouping,
    pub closed: BTreeSet<ProjectId>,
    /// In the order the user dragged them to.
    pub projects: Vec<ProjectId>,
    pub pins: Vec<ThreadId>,
    /// The project whose threads the list shows.
    pub place: Option<ProjectId>,
    pub narrow: bool,
    /// The page for the first start was left.
    pub started: bool,
    /// The changes beside the chat: whether they are shown, how wide and in how many columns.
    pub reviewing: bool,
    pub workspace: Option<f32>,
    pub split: bool,
    pub ignore_space: bool,
    pub settings: Settings,
    pub shortcuts: Shortcuts,
    /// What a terminal of this computer starts instead of the shell of the system, by the id of the program.
    pub shell: Option<String>,
    /// The addresses of the other computers.
    pub machines: Vec<String>,
    /// Models that are not offered, by their account.
    pub hidden: BTreeSet<(String, String)>,
    pub starred: BTreeSet<(String, String)>,
    /// The agent and model new threads of a project start with: those chosen there last.
    pub usual: BTreeMap<ProjectId, (String, String)>,
    /// Threads whose pull request is watched for their agent.
    pub watched: BTreeMap<ThreadId, crate::watch::Watch>,
    /// The user's own.
    pub themes: Vec<Written>,
    /// Comments on changes that were not sent.
    pub comments: BTreeMap<ThreadId, Vec<Comment>>,
    /// Which changed files the user has seen.
    pub viewed: BTreeMap<ThreadId, Vec<u64>>,
    /// What was typed into files and not saved.
    pub edits: BTreeMap<ThreadId, BTreeMap<String, Edit>>,
}

pub struct Memory {
    path: PathBuf,
    saved: Kept,
    looked: Time,
}

impl Memory {
    /// Reads what the last window left in `folder`.
    pub fn open(folder: &Path) -> Result<(Self, Kept)> {
        let path = folder.join(FILE);
        let kept: Kept = match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).or_else(|_| {
                // Someone may still want the drafts in it, so it is not written over.
                std::fs::rename(&path, path.with_extension("json.unreadable")).map(|()| Kept::default())
            }),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(Kept::default()),
            Err(error) => Err(error),
        }
        .with_context(|| format!("could not read {}", path.display()))?;
        Ok((Self { path, saved: kept.clone(), looked: 0 }, kept))
    }

    /// How long until it is worth looking for changes again, or `None` if it is now.
    pub fn pause(&mut self, now: Time) -> Option<Time> {
        let passed = now.saturating_sub(self.looked);
        if passed < PACE {
            return Some(PACE - passed);
        }
        self.looked = now;
        None
    }

    /// Writes `kept` if it changed. After a failure only the next change is tried.
    pub fn save(&mut self, kept: Kept) -> Result<()> {
        if kept == self.saved {
            return Ok(());
        }
        let bytes = serde_json::to_vec(&kept)?;
        self.saved = kept;
        self.write(&bytes).with_context(|| format!("could not write {}", self.path.display()))
    }

    /// Replaces the file as a whole, so that a crash leaves the old or the new one.
    fn write(&self, bytes: &[u8]) -> std::io::Result<()> {
        if let Some(folder) = self.path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let new = self.path.with_extension("json.new");
        std::fs::write(&new, bytes)?;
        #[cfg(unix)]
        std::fs::set_permissions(&new, std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
        std::fs::rename(&new, &self.path)
    }
}
