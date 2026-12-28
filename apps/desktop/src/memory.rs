//! What the window remembers from one start to the next: what was typed but not sent, and how the sidebar
//! is arranged. It belongs to this window, so it is kept in a file of its own and not by the daemon.

use std::collections::{BTreeMap, BTreeSet};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::{Context, Result};
use crucible_diff::{Aside, Comment};
use crucible_files::{Edit, Habits};
use crucible_proto::{Attachment, ProjectId, ThreadId, Time, TrackedFolder, TurnId};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::alike::{Kin, Rule};
use crate::begun::Begun;
use crate::overview::{Grouping, Order, Section};
use crate::place::{Place, Places};
use crate::settings::Settings;
use crate::shortcuts::Shortcuts;
use crate::stash::Stashed;
use crate::tabs::{Extent, Panel};
use crate::terminals::Rack;
use crate::unsent::Unsent;

const FILE: &str = "window.json";
/// What the user changed about the shortcuts, to be edited by hand as well.
const KEYS: &str = "keybindings.json";
/// How long something typed may stay unsaved.
const PACE: Time = 1000;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    /// The one for a new thread, as earlier versions kept it.
    #[serde(skip_serializing)]
    pub draft: String,
    /// New threads that were begun, and which of them was in the field.
    pub unsent: Vec<Unsent>,
    pub writing: Option<ThreadId>,
    pub drafts: BTreeMap<ThreadId, String>,
    #[serde(skip_serializing)]
    pub attached: Vec<Attachment>,
    pub attached_to: BTreeMap<ThreadId, Vec<Attachment>>,
    /// Drafts put aside.
    pub stash: Vec<Stashed>,
    pub grouping: Grouping,
    /// The parts of it that show only how many threads they have.
    pub folded: BTreeSet<Section>,
    /// When the user did something last, and since when news count.
    pub used: Time,
    pub stale: Time,
    /// The threads they marked as not read.
    pub reminders: BTreeSet<ThreadId>,
    /// The last turn of each thread whose work they reviewed.
    pub reviewed: BTreeMap<ThreadId, TurnId>,
    pub closed: BTreeSet<ProjectId>,
    pub order: Option<Order>,
    /// In the order the user dragged them to.
    pub projects: Vec<ProjectId>,
    pub pins: Vec<ThreadId>,
    /// Whether the snoozed and the settled threads are listed.
    pub snoozed: bool,
    pub settled: bool,
    /// The pull requests of threads as they were last seen, the newest first.
    pub seen_pulls: Vec<(ThreadId, crucible_proto::Pull)>,
    /// The projects whose threads the list shows, or none if it shows all.
    pub scope: Vec<ProjectId>,
    /// The areas the projects are in, and the one the list shows.
    pub areas: Vec<crate::areas::Area>,
    pub area: Option<String>,
    /// The addresses of the computers the list leaves out, with nothing for this one.
    pub without: Vec<Option<String>>,
    /// What tells which projects are the same, and what the user decided about some of them.
    pub kin: BTreeMap<ProjectId, Kin>,
    pub rules: BTreeMap<ProjectId, Rule>,
    pub narrow: bool,
    /// Where the window stood.
    pub window: Option<Place>,
    /// The same for the screens in windows of their own.
    pub screens: Places,
    /// How wide the list is, unless it is as wide as at first.
    pub wide: Option<f32>,
    /// The threads whose infos are shown beside the chat other than usual: not there, or there where that is not usual.
    pub bare: BTreeSet<ThreadId>,
    /// How the terminals of the threads are shown.
    pub terminals: Vec<Rack>,
    /// The page for the first start was left.
    pub started: bool,
    /// What stands beside the chats.
    pub panels: BTreeMap<ThreadId, Panel>,
    /// How wide it is where it is as wide in every thread.
    pub panels_wide: Option<f32>,
    /// Which changes were chosen last.
    pub extent: Extent,
    /// The tabs that were closed last.
    pub closed_tabs: crate::tabs::closed::Closed,
    /// Whether changes are shown in two columns.
    pub split: bool,
    pub aside: Aside,
    pub files: Habits,
    pub settings: Settings,
    pub rows: crate::sidebar::Layout,
    /// In which order the card with the details of a thread shows what it does.
    pub details: crate::info::order::Order,
    /// The parts of it that are folded away or open, other than at first.
    pub turned: BTreeSet<crate::info::lines::Part>,
    /// The programs it opens the folder in.
    pub programs: crate::info::face::Programs,
    /// The pages looked at last in the browser.
    pub visits: crate::browser::visits::Visits,
    /// What was looked for last in the list of threads, the newest first.
    pub searched: Vec<String>,
    /// The warnings about a computer that the user put away.
    pub strains: Vec<crate::strain::Hidden>,
    /// The limits that are not told to run out, until they start over.
    pub quiet_limits: Vec<crate::sidebar::ends::Quiet>,
    /// What an update of everything goes on with in the next window.
    pub updating: Option<crate::everything::run::Kept>,
    /// What the page of the usage shows.
    pub usage: crate::usage::Shown,
    /// What the pages of the pull requests and the issues show, and what was kept of it under names.
    pub pulls: crate::pull_list::Wanted,
    pub pull_views: Vec<crate::views::View<crate::pull_list::Wanted>>,
    pub issues: crate::issue_list::Wanted,
    pub issue_views: Vec<crate::views::View<crate::issue_list::Wanted>>,
    /// Read here only where the file of their own is still missing.
    #[serde(skip_serializing)]
    pub shortcuts: Shortcuts,
    /// What a terminal of this computer starts instead of the shell of the system, by the id of the program.
    pub shell: Option<String>,
    pub voice: crate::voice::Wanted,
    /// The addresses of the other computers.
    pub machines: Vec<String>,
    /// What the user calls the computers, and which are not in use.
    pub environments: crate::environments::Kept,
    /// Models that are not offered, by their account.
    pub hidden: BTreeSet<(String, String)>,
    pub starred: BTreeSet<(String, String)>,
    /// How a pull request was merged the last time.
    pub merging: Option<crucible_proto::Merging>,
    /// The agent and model new threads of a project start with: those chosen there last.
    pub usual: BTreeMap<ProjectId, (String, String)>,
    /// The user's own, as they stand in files.
    pub themes: Vec<serde_json::Value>,
    /// Comments on changes that were not sent.
    pub comments: BTreeMap<ThreadId, Vec<Comment>>,
    /// Which changed files the user has seen.
    pub viewed: BTreeMap<ThreadId, Vec<u64>>,
    /// The branches chosen to compare changes to.
    pub bases: BTreeMap<ThreadId, String>,
    /// The other repositories of the project that the user added to a thread.
    pub repositories: BTreeMap<ThreadId, Vec<TrackedFolder>>,
    /// Reviews of pull requests that were not sent.
    pub begun: Vec<Begun>,
    /// What was typed into files and not saved.
    pub edits: BTreeMap<ThreadId, BTreeMap<String, Edit>>,
}

pub struct Memory {
    path: PathBuf,
    /// When the file of the shortcuts was last written, as far as it was read.
    keys: Option<SystemTime>,
    saved: Kept,
    looked: Time,
}

impl Memory {
    /// Reads what the last window left in `folder`.
    pub fn open(folder: &Path) -> Result<(Self, Kept)> {
        let path = folder.join(FILE);
        let mut kept: Kept = match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).or_else(|_| {
                // Someone may still want what is lost of it, so it is not written over.
                std::fs::copy(&path, path.with_extension("json.unreadable"))?;
                Ok(serde_json::from_slice(&bytes).map_or_else(|_| Kept::default(), mended))
            }),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(Kept::default()),
            Err(error) => Err(error),
        }
        .with_context(|| format!("could not read {}", path.display()))?;
        let mut memory = Self { path, keys: None, saved: Kept::default(), looked: 0 };
        match memory.changed_keys() {
            Some(Ok(keys)) => kept.shortcuts = keys,
            // The usual keys work, and the window says so when it looks again.
            Some(Err(_)) => (kept.shortcuts, memory.keys) = (Shortcuts::default(), None),
            // The next time it is saved the file is written.
            None if !kept.shortcuts.is_empty() => {
                memory.saved = Kept { shortcuts: Shortcuts::default(), ..kept.clone() };
                return Ok((memory, kept));
            }
            None => {}
        }
        memory.saved = kept.clone();
        Ok((memory, kept))
    }

    pub fn keys_file(&self) -> PathBuf {
        self.path.with_file_name(KEYS)
    }

    /// The shortcuts in their file if someone else wrote it since it was last looked at.
    pub fn changed_keys(&mut self) -> Option<Result<Shortcuts>> {
        let path = self.keys_file();
        let written = std::fs::metadata(&path).and_then(|it| it.modified()).ok()?;
        if self.keys == Some(written) {
            return None;
        }
        self.keys = Some(written);
        let read = || anyhow::Ok(serde_json::from_slice(&std::fs::read(&path)?)?);
        let read = read().with_context(|| format!("could not read {}", path.display()));
        if let Ok(it) = &read {
            self.saved.shortcuts = Clone::clone(it);
        }
        Some(read)
    }

    /// Writes the shortcuts, also if there are none yet, so that there is something to edit.
    pub fn write_keys(&mut self, keys: &Shortcuts) -> Result<()> {
        let path = self.keys_file();
        let write = || {
            // What someone wrote by hand and got wrong is still theirs.
            let had = std::fs::read(&path).ok();
            if had.is_some_and(|it| serde_json::from_slice::<Shortcuts>(&it).is_err()) {
                std::fs::rename(&path, path.with_extension("json.unreadable"))?;
            }
            write(&path, format!("{}\n", serde_json::to_string_pretty(keys)?).as_bytes())?;
            anyhow::Ok(std::fs::metadata(&path)?.modified()?)
        };
        self.keys = Some(write().with_context(|| format!("could not write {}", path.display()))?);
        self.saved.shortcuts = keys.clone();
        Ok(())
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
        if kept.shortcuts != self.saved.shortcuts {
            // Only the next change is tried again.
            self.saved.shortcuts = kept.shortcuts.clone();
            self.write_keys(&kept.shortcuts)?;
        }
        if kept == self.saved {
            return Ok(());
        }
        let bytes = serde_json::to_vec(&kept)?;
        self.saved = kept;
        write(&self.path, &bytes).with_context(|| format!("could not write {}", self.path.display()))
    }
}

/// Another version may have written some of it in another way. Only that is as at first then, and all else stays.
fn mended(found: Value) -> Kept {
    let mut whole = serde_json::to_value(Kept::default()).unwrap_or_default();
    take(&mut whole, &mut Vec::new(), found);
    serde_json::from_value(whole).unwrap_or_default()
}

/// Puts `found` in its place, or else those parts of it that can be read there.
fn take(whole: &mut Value, path: &mut Vec<String>, found: Value) {
    let Some(before) = put(whole, path, found.clone()) else { return };
    match found {
        Value::Object(parts) => {
            if !before.is_object() && put(whole, path, Value::Object(Map::new())).is_some() {
                return;
            }
            for (key, part) in parts {
                path.push(key);
                take(whole, path, part);
                path.pop();
            }
        }
        Value::Array(parts) => {
            let mut good = Vec::new();
            for part in parts {
                good.push(part);
                if put(whole, path, Value::Array(good.clone())).is_some() {
                    good.pop();
                }
            }
        }
        _ => {}
    }
}

/// Gives back what was there before, and leaves it there, if the whole could not be read with the new.
fn put(whole: &mut Value, path: &[String], new: Value) -> Option<Value> {
    fn place<'a>(whole: &'a mut Value, path: &[String]) -> &'a mut Value {
        path.iter().fold(whole, |at, key| &mut at[key.as_str()])
    }
    let missing = path.split_last().is_some_and(|(key, above)| place(whole, above).get(key).is_none());
    let before = std::mem::replace(place(whole, path), new);
    if Kept::deserialize(&*whole).is_ok() {
        return None;
    }
    if let Some((key, above)) = path.split_last().filter(|_| missing) {
        place(whole, above).as_object_mut().map(|it| it.remove(key));
    } else {
        *place(whole, path) = before.clone();
    }
    Some(before)
}

/// Where the last window stood, for one that is about to open and does not have the rest yet.
pub fn place(folder: &Path) -> Option<Place> {
    #[derive(Deserialize)]
    struct Kept {
        window: Option<Place>,
    }
    let bytes = std::fs::read(folder.join(FILE)).ok()?;
    serde_json::from_slice::<Kept>(&bytes).ok()?.window
}

/// Replaces the file as a whole, so that a crash leaves the old or the new one.
pub fn write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let new = path.with_extension("json.new");
    std::fs::write(&new, bytes)?;
    #[cfg(unix)]
    std::fs::set_permissions(&new, std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
    std::fs::rename(&new, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    const OTHER: &str = r#"[{ "key": "f9", "command": "chat.new" }]"#;

    #[test]
    fn what_another_version_wrote_differently_costs_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        let thread = ThreadId::new();
        let kept = Kept {
            drafts: [(thread, "half a thought".to_owned())].into(),
            started: true,
            settings: Settings { size: 110, wrap: false, ..Settings::default() },
            ..Kept::default()
        };
        let mut file = serde_json::to_value(&kept).unwrap();
        file["usage"]["period"] = "decade".into();
        file["settings"]["quits"] = "never".into();
        file["settings"]["brightness"] = 7.into();
        file["drafts"]["no thread"] = "lost".into();
        file["pins"] = serde_json::json!([thread, "no thread"]);
        file["window"] = "somewhere".into();
        file["later"] = "not known here".into();
        std::fs::write(dir.path().join(FILE), file.to_string()).unwrap();
        let (_, found) = Memory::open(dir.path()).unwrap();
        let (found, wanted) = (
            serde_json::to_value(found).unwrap(),
            serde_json::to_value(Kept { pins: vec![thread], ..kept }).unwrap(),
        );
        for (key, it) in wanted.as_object().unwrap() {
            assert_eq!(&found[key], it, "{key}");
        }
        let aside = std::fs::read_to_string(dir.path().join("window.json.unreadable")).unwrap();
        assert!(aside.contains("decade"));
    }

    #[test]
    fn shortcuts_move_into_a_file_of_their_own() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(FILE), r#"{ "shortcuts": { "terminal": "none" } }"#).unwrap();
        let (mut memory, kept) = Memory::open(dir.path()).unwrap();
        assert!(!kept.shortcuts.is_empty() && !memory.keys_file().exists());
        memory.save(kept.clone()).unwrap();
        assert!(memory.keys_file().exists() && memory.changed_keys().is_none());
        assert_eq!(Memory::open(dir.path()).unwrap().1.shortcuts, kept.shortcuts);
        assert!(!std::fs::read_to_string(dir.path().join(FILE)).unwrap().contains("terminal.toggle"));
    }

    #[test]
    fn shortcuts_that_cannot_be_read_are_said_and_kept() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(KEYS), "[{ \"key\": ").unwrap();
        let (mut memory, mut kept) = Memory::open(dir.path()).unwrap();
        assert!(kept.shortcuts.is_empty());
        assert!(memory.changed_keys().is_some_and(|it| it.is_err()) && memory.changed_keys().is_none());
        // Nothing is written as long as nothing is changed.
        memory.save(kept.clone()).unwrap();
        assert!(std::fs::read_to_string(memory.keys_file()).unwrap().starts_with("[{ \"key\": "));
        kept.shortcuts = serde_json::from_str(OTHER).unwrap();
        memory.save(kept).unwrap();
        let old = dir.path().join("keybindings.json.unreadable");
        assert!(std::fs::read_to_string(old).unwrap().starts_with("[{ \"key\": "));
        assert!(std::fs::read_to_string(memory.keys_file()).unwrap().contains("f9"));
    }
}
