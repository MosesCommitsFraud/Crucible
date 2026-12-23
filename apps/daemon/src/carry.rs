//! Remembers which turns ended with the daemon, so that the next one goes on with them.

use std::collections::BTreeMap;
use std::path::PathBuf;

use crucible_client::Profile;
use crucible_core::CutShort;
use crucible_proto::{ThreadId, Time};
use serde::{Deserialize, Serialize};

const FILE: &str = "cut-short.json";
/// A thread that goes on this often within so long may be what ends the daemon. Then it is left alone.
const MOST: usize = 3;
const WITHIN: Time = 5 * 60 * 1000;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    cut: Vec<CutShort>,
    went_on: BTreeMap<ThreadId, Vec<Time>>,
}

pub struct Carry {
    path: PathBuf,
    kept: Kept,
}

impl Carry {
    /// A file that cannot be read counts as empty.
    pub fn open(profile: &Profile) -> Self {
        let path = profile.data().join(FILE);
        let kept =
            std::fs::read(&path).ok().and_then(|it| serde_json::from_slice(&it).ok()).unwrap_or_default();
        Self { path, kept }
    }

    /// At the end of the daemon.
    pub fn keep(&mut self, cut: Vec<CutShort>) {
        self.kept.cut = cut;
        self.save();
    }

    /// The turns that were kept, and those of a daemon that came to no proper end. Without the ones that went on too
    /// often lately.
    pub fn take(&mut self, more: Vec<CutShort>, now: Time) -> Vec<CutShort> {
        let mut cut = std::mem::take(&mut self.kept.cut);
        cut.extend(more);
        cut.sort_unstable();
        cut.dedup();
        for times in self.kept.went_on.values_mut() {
            times.retain(|it| now.saturating_sub(*it) < WITHIN);
        }
        self.kept.went_on.retain(|_, times| !times.is_empty());
        cut.retain(|it| self.kept.went_on.get(&it.0).is_none_or(|times| times.len() < MOST));
        self.save();
        cut
    }

    pub fn went_on(&mut self, thread: ThreadId, now: Time) {
        self.kept.went_on.entry(thread).or_default().push(now);
        self.save();
    }

    fn save(&self) {
        let saved = serde_json::to_vec(&self.kept).map_err(std::io::Error::from);
        if let Err(error) = saved.and_then(|it| std::fs::write(&self.path, it)) {
            log::warn!("{}: {error}", self.path.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use crucible_proto::TurnId;

    use super::*;

    #[test]
    fn what_was_cut_short_is_told_once_and_not_for_ever() {
        let folder = tempfile::tempdir().unwrap();
        let profile = Profile::new(folder.path());
        let [kept, crashed] = [(); 2].map(|()| CutShort(ThreadId::new(), TurnId::new(), false));
        let mut carry = Carry::open(&profile);
        carry.keep(vec![kept]);

        let mut next = Carry::open(&profile);
        let mut both = vec![kept, crashed];
        both.sort_unstable();
        assert_eq!(next.take(vec![crashed, kept], 0), both);
        assert_eq!(Carry::open(&profile).take(Vec::new(), 0), []);

        // It goes on three times in a row, then somebody has to look at it.
        for at in 0..3 {
            assert_eq!(next.take(vec![kept], at), [kept]);
            next.went_on(kept.0, at);
        }
        assert_eq!(Carry::open(&profile).take(vec![kept], 3), []);
        assert_eq!(Carry::open(&profile).take(vec![kept], WITHIN + 2), [kept]);
    }
}
