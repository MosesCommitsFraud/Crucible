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

    pub fn from_environment() -> Result<Self> {
        if let Some(data) = std::env::var_os(DATA).filter(|it| !it.is_empty()) {
            return Ok(Self::new(std::path::absolute(data)?));
        }
        let base = dirs::data_local_dir().context("this system has no folder for application data")?;
        Ok(Self::new(base.join("Crucible")))
    }

    pub fn data(&self) -> &Path {
        &self.data
    }

    pub fn database(&self) -> PathBuf {
        self.data.join("state.db")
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

/// FNV-1a: the same in every build, which the standard library's hasher does not promise.
fn fingerprint(bytes: &[u8]) -> u64 {
    bytes
        .iter()
        .fold(0xcbf2_9ce4_8422_2325, |hash, byte| (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3))
}
