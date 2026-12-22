//! Where one installation keeps its data, and the address that follows from it.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

/// Overrides the data folder, for tests and a second installation.
const DATA: &str = "CRUCIBLE_DATA";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    data: PathBuf,
}

impl Profile {
    pub fn new(data: impl Into<PathBuf>) -> Self {
        Self { data: data.into() }
    }

    /// The folder that was named for this run. None where it would be the one of the user.
    pub fn named() -> Result<Option<Self>> {
        let data = std::env::var_os(DATA).filter(|it| !it.is_empty());
        Ok(data.map(std::path::absolute).transpose()?.map(Self::new))
    }

    pub fn from_environment() -> Result<Self> {
        if let Some(named) = Self::named()? {
            return Ok(named);
        }
        let base = local_data(|name| std::env::var_os(name).map(PathBuf::from), std::env::home_dir());
        Ok(Self::new(base.context("this system has no folder for application data")?.join("Crucible")))
    }

    pub fn data(&self) -> &Path {
        &self.data
    }

    pub fn database(&self) -> PathBuf {
        self.data.join("state.db")
    }

    /// Copies of the database.
    pub fn backups(&self) -> PathBuf {
        self.data.join("backups")
    }

    /// Worktrees the daemon made for threads.
    pub fn worktrees(&self) -> PathBuf {
        self.data.join("worktrees")
    }

    /// Where threads without a project work.
    pub fn folders(&self) -> PathBuf {
        self.data.join("folders")
    }

    /// What the providers' programs keep for accounts that were added in Crucible.
    pub fn accounts(&self) -> PathBuf {
        self.data.join("accounts")
    }

    /// Images that messages have.
    pub fn attachments(&self) -> PathBuf {
        self.data.join("attachments")
    }

    /// The daemon itself, where it can not run from where it was installed.
    pub fn programs(&self) -> PathBuf {
        self.data.join("programs")
    }

    /// Keys of other computers that were confirmed in Crucible.
    pub fn known_hosts(&self) -> PathBuf {
        self.data.join("known_hosts")
    }

    pub fn log(&self) -> PathBuf {
        self.data.join("crucibled.log")
    }

    /// Held by the daemon while it runs.
    pub fn lock(&self) -> PathBuf {
        self.data.join("crucibled.lock")
    }

    /// The socket's path, or the name of the pipe on Windows.
    pub fn endpoint(&self) -> PathBuf {
        if cfg!(windows) {
            let name = self.data.to_string_lossy().to_lowercase();
            return PathBuf::from(format!(r"\\.\pipe\crucible-{:016x}", fingerprint(name.as_bytes())));
        }
        self.data.join("crucibled.sock")
    }

    /// The variable that gives another process this profile.
    pub(crate) fn variable(&self) -> (&'static str, &Path) {
        (DATA, &self.data)
    }
}

/// The user's folder for data that stays on this computer.
fn local_data(variable: impl Fn(&str) -> Option<PathBuf>, home: Option<PathBuf>) -> Option<PathBuf> {
    // A relative path would depend on where the program was started.
    let set = |name| variable(name).filter(|path| path.is_absolute());
    let home = home.filter(|path| path.is_absolute());
    if cfg!(windows) {
        set("LOCALAPPDATA").or_else(|| Some(home?.join("AppData").join("Local")))
    } else if cfg!(target_os = "macos") {
        Some(home?.join("Library").join("Application Support"))
    } else {
        set("XDG_DATA_HOME").or_else(|| Some(home?.join(".local").join("share")))
    }
}

/// FNV-1a: the same in every build, which the standard library's hasher does not promise.
pub(crate) fn fingerprint(bytes: &[u8]) -> u64 {
    bytes
        .iter()
        .fold(0xcbf2_9ce4_8422_2325, |hash, byte| (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_data_folder_is_absolute_or_missing() {
        let home = std::env::temp_dir();
        assert!(local_data(|_| None, Some(home.clone())).unwrap().starts_with(&home));
        assert!(local_data(|_| Some("relative".into()), Some(home.clone())).unwrap().starts_with(&home));
        assert_eq!(local_data(|_| None, Some("relative".into())), None);
        assert_eq!(local_data(|_| None, None), None);
    }

    #[cfg(windows)]
    #[test]
    fn the_pipe_name_ignores_case_as_windows_paths_do() {
        assert_eq!(Profile::new("C:\\Data").endpoint(), Profile::new("c:\\data").endpoint());
        assert_ne!(Profile::new("C:\\Data").endpoint(), Profile::new("C:\\Other").endpoint());
    }
}
