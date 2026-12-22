//! How a new version takes the place of this one. It depends on what brought this one here.

use std::path::{Path, PathBuf};
use std::process::Command;

use super::source::Offer;

#[derive(Clone, Debug, PartialEq)]
pub enum Way {
    /// The setup of Windows installed it into this folder.
    Setup(PathBuf),
    /// It runs from this one file.
    AppImage(PathBuf),
    /// Someone else looks after it, as with a `.deb`. Crucible only says that there is something newer.
    ByHand,
}

/// Why it did not work, in words for the user or in those of the system.
#[derive(Debug, PartialEq)]
pub enum Refused {
    /// An agent, a terminal or the daemon still runs from the folder.
    Busy,
    Failed(String),
}

impl From<String> for Refused {
    fn from(said: String) -> Self {
        Self::Failed(said)
    }
}

impl Way {
    pub fn of_this() -> Self {
        let image = std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|it| it.is_file());
        if let Some(image) = image {
            return Self::AppImage(image);
        }
        let own = std::env::current_exe().ok();
        match own.as_deref().and_then(Path::parent).filter(|it| is_set_up(it)) {
            Some(root) => Self::Setup(root.to_owned()),
            None => Self::ByHand,
        }
    }

    /// Starts what brings `offer`, which lies in `file`. This program has to end then.
    pub fn install(&self, offer: &Offer, file: &Path) -> Result<(), Refused> {
        offer.is(file)?;
        match self {
            Self::Setup(root) => set_up(file, root),
            Self::AppImage(image) => {
                replace(image, file)?;
                start(&mut Command::new(image))
            }
            Self::ByHand => Err(Refused::Failed("this version is not updated from within".into())),
        }
    }
}

/// The setup leaves a note in the folder.
fn is_set_up(folder: &Path) -> bool {
    cfg!(windows) && folder.join("install.json").is_file()
}

/// The setup ends every program in the folder. This window ends by itself; a daemon there may be at work.
fn set_up(setup: &Path, root: &Path) -> Result<(), Refused> {
    if is_busy(root) {
        return Err(Refused::Busy);
    }
    start(Command::new(setup).args(["--quiet", "--root"]).arg(root))
}

#[cfg(windows)]
fn is_busy(root: &Path) -> bool {
    !rune_update::win_install::running_exe(&root.join("crucibled.exe")).is_empty()
}

/// Only Windows has the setup.
#[cfg(not(windows))]
fn is_busy(_: &Path) -> bool {
    false
}

/// Puts `file` in the place of `image` in one step, so that there is always a whole one.
fn replace(image: &Path, file: &Path) -> Result<(), String> {
    let next = image.with_extension("new");
    let put = || {
        std::fs::copy(file, &next)?;
        std::fs::set_permissions(&next, std::fs::metadata(image)?.permissions())?;
        std::fs::File::options().write(true).open(&next)?.sync_all()?;
        std::fs::rename(&next, image)
    };
    put().map_err(|error: std::io::Error| {
        let _ = std::fs::remove_file(&next);
        format!("{}: {error}", image.display())
    })
}

fn start(command: &mut Command) -> Result<(), Refused> {
    // The next one brings its own.
    for name in ["APPDIR", "APPIMAGE", "ARGV0", "OWD"] {
        command.env_remove(name);
    }
    command.spawn().map(drop).map_err(|error| Refused::Failed(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_file_takes_the_place_of_the_old_one_or_nothing_changes() {
        let folder = tempfile::tempdir().unwrap();
        let (image, file) = (folder.path().join("Crucible.AppImage"), folder.path().join("loaded"));
        std::fs::write(&image, "old").unwrap();
        assert!(replace(&image, &file).is_err());
        assert_eq!(std::fs::read_to_string(&image).unwrap(), "old");
        std::fs::write(&file, "new").unwrap();
        replace(&image, &file).unwrap();
        assert_eq!(std::fs::read_to_string(&image).unwrap(), "new");
        assert!(file.exists() && !image.with_extension("new").exists());
    }

    #[test]
    fn only_the_setup_of_windows_leaves_a_note() {
        let folder = tempfile::tempdir().unwrap();
        assert!(!is_set_up(folder.path()));
        std::fs::write(folder.path().join("install.json"), "{}").unwrap();
        assert_eq!(is_set_up(folder.path()), cfg!(windows));
    }

    #[test]
    fn a_file_that_was_changed_is_not_started() {
        let folder = tempfile::tempdir().unwrap();
        let (image, file) = (folder.path().join("Crucible.AppImage"), folder.path().join("loaded"));
        std::fs::write(&image, "old").unwrap();
        std::fs::write(&file, "x").unwrap();
        let refused = Way::AppImage(image.clone()).install(&Offer::still("1.0.0"), &file);
        assert!(matches!(refused, Err(Refused::Failed(_))));
        assert_eq!(std::fs::read_to_string(&image).unwrap(), "old");
    }
}
