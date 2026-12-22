//! Keys for commands of an agent, each in a file that nobody but the user can read. They go after a day.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use crucible_client::Profile;
use crucible_proto::{Failure, FailureKind, ItemId, LONGEST_KEY};

/// Messages name the files by these.
const FOLDER: [&str; 2] = ["secrets", "files"];
const KEPT: Duration = Duration::from_secs(24 * 60 * 60);
const ROUND: Duration = Duration::from_secs(60 * 60);

#[derive(Clone)]
pub struct KeyFiles(PathBuf);

impl KeyFiles {
    pub fn new(profile: &Profile) -> Self {
        Self(FOLDER.iter().fold(profile.data().to_owned(), |all, it| all.join(it)))
    }

    /// Returns the path of its file.
    pub fn keep(&self, key: &str) -> Result<String, Failure> {
        if key.trim().is_empty() || key.len() > LONGEST_KEY {
            return Err(Failure::new(FailureKind::Invalid, "a key has 1 to 4096 letters"));
        }
        let path = self.0.join(ItemId::new().to_string().replace('-', ""));
        let written =
            std::fs::create_dir_all(&self.0).and_then(|()| crate::private::write(&path, key.as_bytes()));
        written
            .map_err(|error| Failure::new(FailureKind::Internal, format!("the key was not kept: {error}")))?;
        let path =
            path.to_str().ok_or_else(|| Failure::new(FailureKind::Internal, "this path has no text"))?;
        Ok(path.to_owned())
    }

    /// Keeps each of them, or none.
    pub fn keep_all(&self, keys: &BTreeMap<String, String>) -> Result<BTreeMap<String, String>, Failure> {
        let mut files = BTreeMap::new();
        for (name, key) in keys {
            match self.keep(key.trim()) {
                Ok(file) => files.insert(name.clone(), file),
                Err(failure) => {
                    self.remove(files.values());
                    return Err(failure);
                }
            };
        }
        Ok(files)
    }

    pub fn remove<'a>(&self, files: impl Iterator<Item = &'a String>) {
        for file in files {
            if let Err(error) = std::fs::remove_file(file) {
                log::warn!("a key that nobody needs stays: {error}");
            }
        }
    }

    /// Removes those that are too old, now and then.
    pub async fn look_after(self) {
        let mut rounds = tokio::time::interval(ROUND);
        loop {
            rounds.tick().await;
            let all = self.clone();
            let _ = tokio::task::spawn_blocking(move || all.tidy(KEPT)).await;
        }
    }

    fn tidy(&self, kept: Duration) {
        let Ok(entries) = std::fs::read_dir(&self.0) else { return };
        for entry in entries.flatten() {
            let age = entry.metadata().and_then(|it| it.modified()).ok().and_then(|it| it.elapsed().ok());
            if age.is_some_and(|it| it >= kept)
                && let Err(error) = std::fs::remove_file(entry.path())
            {
                log::warn!("an old key stays: {error}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use crucible_proto::{KeptKey, kept_keys_in};

    use super::*;

    #[test]
    fn a_key_lies_in_a_file_that_a_message_can_name_until_it_is_old() {
        let dir = tempfile::tempdir().unwrap();
        let files = KeyFiles(FOLDER.iter().fold(dir.path().to_owned(), |all, it| all.join(it)));
        files.tidy(KEPT);
        let file = files.keep("s3cret").unwrap();
        assert_ne!(files.keep("s3cret").unwrap(), file);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "s3cret");
        let named = KeptKey { name: "KEY".into(), file: file.clone() };
        assert_eq!(kept_keys_in(&named.written()).pop().unwrap().1, named);
        files.tidy(KEPT);
        assert!(std::fs::exists(&file).unwrap());
        files.tidy(Duration::ZERO);
        assert!(!std::fs::exists(&file).unwrap());
        let all = |second: &str| BTreeMap::from([("a".into(), " one ".into()), ("b".into(), second.into())]);
        let both = files.keep_all(&all("two")).unwrap();
        assert_eq!(std::fs::read_to_string(&both["a"]).unwrap(), "one");
        files.remove(both.values());
        assert!(files.keep_all(&all(" ")).is_err());
        assert_eq!(std::fs::read_dir(&files.0).unwrap().count(), 0, "none stays if one cannot");
        for wrong in [String::new(), " \n".into(), "a".repeat(LONGEST_KEY + 1)] {
            let failure = files.keep(&wrong).unwrap_err();
            assert_eq!(failure.kind, FailureKind::Invalid);
        }
    }
}
