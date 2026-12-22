//! Files that nobody else on this computer may read.

use std::io::Write;
use std::path::Path;

/// Whole or not at all.
pub fn write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let new = path.with_extension("new");
    let _ = std::fs::remove_file(&new);
    #[cfg(windows)]
    let mut file = crucible_client::owner::file(&new)?;
    #[cfg(not(windows))]
    let mut file = {
        let mut options = std::fs::OpenOptions::new();
        std::os::unix::fs::OpenOptionsExt::mode(options.write(true).create_new(true), 0o600).open(&new)?
    };
    file.write_all(bytes)?;
    // Windows renames nothing that is open.
    drop(file);
    std::fs::rename(&new, path)
}

/// Reads one, and closes it to everyone else if an older Crucible left it open to them.
pub fn read(path: &Path) -> std::io::Result<Vec<u8>> {
    let bytes = std::fs::read(path)?;
    if let Err(error) = write(path, &bytes) {
        log::warn!("{} may be open to other users: {error}", path.display());
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn a_file_is_replaced_and_read_again() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("services.json");
        // As an older Crucible left it.
        std::fs::write(&path, b"old").unwrap();
        assert_eq!(read(&path).unwrap(), b"old");
        write(&path, b"new").unwrap();
        assert_eq!(read(&path).unwrap(), b"new");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
        assert!(read(&dir.path().join("none")).is_err());
        #[cfg(unix)]
        {
            let mode =
                std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(&path).unwrap().permissions());
            assert_eq!(mode & 0o777, 0o600);
        }
    }
}
