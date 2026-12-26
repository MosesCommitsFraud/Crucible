//! What terminals show is kept on disk, so that they come back with the next daemon. What ran in them has ended with
//! this one, so a new shell goes on below the old text once somebody looks.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crucible_client::Profile;
use crucible_proto::{TerminalId, TerminalPlace};
use crucible_pty::Size;
use serde::{Deserialize, Serialize};

use crate::terminals::Terminals;

const FOLDER: &str = "terminals";
/// So much of the text is lost at most if the daemon comes to no proper end.
const OFTEN: Duration = Duration::from_secs(15);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kept {
    pub id: TerminalId,
    pub place: TerminalPlace,
    /// Of what it was opened for, or empty.
    pub name: String,
    /// It is over once its thread is done.
    pub ends: bool,
    pub folder: PathBuf,
    pub environment: Vec<(OsString, OsString)>,
    pub columns: u16,
    pub rows: u16,
    /// What makes a screen of this size show the same.
    pub text: String,
}

impl Kept {
    pub fn size(&self) -> Size {
        Size { columns: self.columns, rows: self.rows }
    }

    /// The text, ready for a new shell: whatever program left the screen in some state is gone.
    pub fn above(&self) -> Vec<u8> {
        self.above_one(cfg!(windows))
    }

    fn above_one(&self, draws_from_the_top: bool) -> Vec<u8> {
        // Back to the first screen, the usual margins, letters and keys, and no mouse or pasted text for a program.
        // New margins take the cursor to the top, so it is put back to where the text ends.
        let plain = "\x1b[?1049l\x1b[?6l\x1b7\x1b[r\x1b8\x1b[0m\x1b(B\x1b[4l\x1b[?1l\x1b>\x1b[?7h\x1b[?25h\x1b[?1000l\x1b[?1002l\
            \x1b[?1003l\x1b[?1004l\x1b[?1005l\x1b[?1006l\x1b[?2004l\x1b[0 q\x1b]2;\x07";
        // The console of Windows believes that the screen is empty and draws from its top.
        let below = if draws_from_the_top {
            format!("\x1b[{};1H{}\x1b[H", self.rows, "\r\n".repeat(self.rows.into()))
        } else {
            "\r\n".to_owned()
        };
        [&self.text, plain, &below].concat().into_bytes()
    }
}

/// Those of the daemon before that still belong somewhere. One that cannot be read is left out.
pub fn read(profile: &Profile, exists: impl Fn(TerminalPlace) -> bool) -> Vec<Kept> {
    let Ok(files) = fs::read_dir(profile.data().join(FOLDER)) else { return Vec::new() };
    let read = |path: PathBuf| serde_json::from_slice::<Kept>(&fs::read(path).ok()?).ok();
    files
        .flatten()
        .filter_map(|it| read(it.path()))
        .filter(|it| it.folder.is_dir() && exists(it.place))
        .collect()
}

/// Writes down what has changed since the last time, and forgets those that were closed.
pub fn keep(profile: &Profile, terminals: &Terminals) {
    let folder = profile.data().join(FOLDER);
    let (all, changed) = terminals.changed_since();
    if (!changed.is_empty() || folder.exists())
        && let Err(error) = write(&folder, &all, &changed)
    {
        log::warn!("the text of the terminals was not kept: {error}");
    }
}

fn write(folder: &Path, all: &BTreeSet<TerminalId>, changed: &[Kept]) -> std::io::Result<()> {
    fs::create_dir_all(folder)?;
    // One that cannot be written takes nothing from the others, nor keeps a closed one.
    let mut done = Ok(());
    for it in changed {
        done = done
            .and(crate::private::write(&folder.join(format!("{}.json", it.id)), &serde_json::to_vec(it)?));
    }
    let names: BTreeSet<_> = all.iter().map(|it| OsString::from(format!("{it}.json"))).collect();
    for file in fs::read_dir(folder)?.flatten().filter(|it| !names.contains(&it.file_name())) {
        done = done.and(fs::remove_file(file.path()));
    }
    done
}

pub async fn keep_on(profile: Profile, terminals: Terminals) {
    loop {
        tokio::time::sleep(OFTEN).await;
        let (profile, terminals) = (profile.clone(), terminals.clone());
        let _ = tokio::task::spawn_blocking(move || keep(&profile, &terminals)).await;
    }
}

#[cfg(test)]
mod tests {
    use crucible_proto::ProjectId;
    use crucible_term::Screen;

    use super::*;

    fn kept(text: String) -> Kept {
        Kept {
            id: TerminalId::new(),
            place: TerminalPlace::Project { project: ProjectId::new() },
            name: String::new(),
            ends: false,
            folder: PathBuf::new(),
            environment: Vec::new(),
            columns: 20,
            rows: 6,
            text,
        }
    }

    #[test]
    fn one_that_cannot_be_kept_takes_nothing_from_the_others() {
        let dir = tempfile::tempdir().unwrap();
        let (blocked, fine) = (kept("one".into()), kept("two".into()));
        let place = |it: &Kept| dir.path().join(format!("{}.json", it.id));
        fs::create_dir(place(&blocked)).unwrap();
        fs::write(place(&blocked).join("in the way"), "").unwrap();
        let closed = dir.path().join("closed.json");
        fs::write(&closed, "").unwrap();
        let all = BTreeSet::from([blocked.id, fine.id]);
        assert!(write(dir.path(), &all, &[blocked, fine.clone()]).is_err());
        assert!(place(&fine).is_file() && !closed.exists());
    }

    #[test]
    fn a_new_shell_goes_on_below_the_text() {
        // Nothing on the way out of a program is left, its margins and its own screen neither.
        for left in ["", "\x1b[2;4r\x1b[?6h\x1b[3;1H", "\x1b[?1049h\x1b[2Jeditor"] {
            let kept = kept(format!("$ one\r\nfirst\r\n$ {left}"));
            for from_the_top in [false, true] {
                let mut screen = Screen::new(20, 6);
                screen.feed(&kept.above_one(from_the_top));
                screen.feed(b"$ two\r\nsecond");
                screen.select_all();
                let shown = screen.selected().unwrap();
                let at = |what: &str| shown.find(what).unwrap_or_else(|| panic!("no {what} in {shown:?}"));
                assert!(at("$ one") < at("first") && at("first") < at("$ two") && at("$ two") < at("second"));
                assert!(!shown.contains("editor"));
            }
        }
    }
}
