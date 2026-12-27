//! Files that are copied on one computer and pasted on the other. Those from here are only read once somebody pastes
//! them there. Those from there are fetched into a folder, from which they can be pasted anywhere here.

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, bail, ensure};
use ironrdp_cliprdr::is_windows_device_name;
use ironrdp_cliprdr::pdu::{
    ClipboardFileAttributes as Attributes, FileContentsFlags as Wanted, FileContentsRequest,
    FileContentsResponse, FileDescriptor,
};

/// How many files and folders are offered there at once. More would make the desktop wait for the list.
const MOST: usize = 20_000;
/// The longest name with its folders, in units of UTF-16. The library leaves out longer ones, and all after them would
/// have another number than here.
const LONGEST: usize = 259;
/// What is asked for at once. The desktop goes on between two of them.
const PART: u32 = 1024 * 1024;
/// The most that is given at once.
const LARGEST_PART: u32 = 64 * 1024 * 1024;
/// Windows counts tenths of microseconds from 1601.
const TICKS: u64 = 10_000_000;
const UNTIL_1970: u64 = 11_644_473_600;

/// What was copied there and has not come yet, as it is just too much to come without being asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Offer {
    pub files: usize,
    /// As far as the other computer says it.
    pub bytes: u64,
    /// Whether it says it of all of them.
    pub is_sure: bool,
}

/// Files and folders of this computer, as the other one gets to know them, each with its place here.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Listing {
    pub told: Vec<FileDescriptor>,
    paths: Vec<PathBuf>,
}

impl Listing {
    /// All that is in there. Nothing if it is too much.
    pub fn of(copied: &[PathBuf]) -> Self {
        let mut all = Self::default();
        if copied.iter().all(|it| all.add(it, None)) {
            return all;
        }
        log::warn!("more than {MOST} files were copied, which are not offered to the remote desktop");
        Self::default()
    }

    /// False once it is too much. What cannot be read, or has a name that Windows does not take, is left out.
    fn add(&mut self, path: &Path, within: Option<&str>) -> bool {
        let Some(name) = path.file_name().and_then(|it| it.to_str()) else { return true };
        let whole = within.map_or_else(|| name.to_owned(), |it| format!("{it}\\{name}"));
        let is_fit = !name.contains(['/', '\\', ':']) && whole.encode_utf16().count() <= LONGEST;
        let Some(about) = fs::metadata(path).ok().filter(|_| is_fit) else {
            log::warn!("a copied file cannot go to the remote desktop");
            return true;
        };
        if self.told.len() >= MOST {
            return false;
        }
        let kind = if about.is_dir() { Attributes::DIRECTORY } else { Attributes::NORMAL };
        let mut told = FileDescriptor::new(name).with_attributes(kind);
        if let Some(within) = within {
            told = told.with_relative_path(within);
        }
        if let Some(ticks) = about.modified().ok().and_then(ticks) {
            told = told.with_last_write_time(ticks);
        }
        if about.is_file() {
            told = told.with_file_size(about.len());
        }
        self.told.push(told);
        self.paths.push(path.to_owned());
        if !about.is_dir() {
            return true;
        }
        let Ok(inside) = fs::read_dir(path) else { return true };
        // A link may lead back to where it is.
        let is_link = |it: &fs::DirEntry| it.file_type().is_ok_and(|it| it.is_symlink());
        let mut inside: Vec<_> = inside.flatten().filter(|it| !is_link(it)).map(|it| it.path()).collect();
        inside.sort();
        inside.iter().all(|it| self.add(it, Some(&whole)))
    }

    /// What the other computer asks for. It only gets what was copied.
    pub fn answer(&self, asked: &FileContentsRequest) -> FileContentsResponse<'static> {
        let stream = asked.stream_id;
        self.read(asked).unwrap_or_else(|error| {
            log::warn!("a copied file could not be read for the remote desktop: {error}");
            FileContentsResponse::new_error(stream)
        })
    }

    fn read(&self, asked: &FileContentsRequest) -> anyhow::Result<FileContentsResponse<'static>> {
        let at = usize::try_from(asked.index)?;
        let mut file = File::open(self.paths.get(at).context("no such file was offered")?)?;
        if asked.flags.contains(Wanted::SIZE) {
            return Ok(FileContentsResponse::new_size_response(asked.stream_id, file.metadata()?.len()));
        }
        ensure!(asked.requested_size <= LARGEST_PART, "too much at once");
        file.seek(SeekFrom::Start(asked.position))?;
        let mut part = Vec::new();
        file.take(asked.requested_size.into()).read_to_end(&mut part)?;
        Ok(FileContentsResponse::new_data_response(asked.stream_id, part))
    }
}

fn ticks(at: SystemTime) -> Option<u64> {
    let since = at.duration_since(UNIX_EPOCH).ok()?;
    let whole = since.as_secs().checked_add(UNTIL_1970)?.checked_mul(TICKS)?;
    whole.checked_add(u64::from(since.subsec_nanos()) / 100)
}

fn time(ticks: u64) -> Option<SystemTime> {
    let seconds = (ticks / TICKS).checked_sub(UNTIL_1970)?;
    UNIX_EPOCH.checked_add(Duration::new(seconds, (ticks % TICKS) as u32 * 100))
}

/// Files that were copied there.
#[derive(Debug, PartialEq, Eq)]
pub struct Found {
    pub told: Vec<FileDescriptor>,
    /// Under which number the other computer keeps them, also when something else is copied there.
    pub lock: Option<u32>,
}

/// A part of one of them that is asked for. Without a position it is the size, in eight bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    pub index: i32,
    pub position: Option<u64>,
    pub size: u32,
}

impl Found {
    pub fn offer(&self) -> Offer {
        let files = || self.told.iter().filter(|it| !is_folder(it));
        Offer {
            files: files().count().max(1),
            bytes: files().filter_map(|it| it.file_size).fold(0, u64::saturating_add),
            is_sure: files().all(|it| it.file_size.is_some()),
        }
    }

    /// Writes them into a folder that is there and empty. `ask` gets a part from the other computer, `came` hears how much
    /// there is. Gives what lies in the folder then.
    pub fn fetch(
        &self,
        into: &Path,
        mut ask: impl FnMut(Part) -> anyhow::Result<Vec<u8>>,
        mut came: impl FnMut(u64),
    ) -> anyhow::Result<Vec<PathBuf>> {
        let (mut roots, mut total) = (Vec::new(), 0);
        for (index, told) in (0..).zip(&self.told) {
            let folders = told.relative_path.iter().flat_map(|it| it.split('\\'));
            let names: Vec<_> =
                folders.chain([told.name.as_str()]).map(|it| fitting(it, cfg!(windows))).collect();
            let path = names.iter().fold(into.to_owned(), |path, it| path.join(it));
            let root = into.join(&names[0]);
            if !roots.contains(&root) {
                roots.push(root);
            }
            if is_folder(told) {
                fs::create_dir_all(&path)?;
                continue;
            }
            fs::create_dir_all(path.parent().unwrap_or(into))?;
            // Never over something, should two have the same name.
            let mut file = File::create_new(&path).with_context(|| told.name.clone())?;
            let size = match told.file_size {
                Some(size) => size,
                None => {
                    let said = ask(Part { index, position: None, size: 8 })?;
                    u64::from_le_bytes(said.as_slice().try_into().context("no size")?)
                }
            };
            let mut position = 0;
            while position < size {
                let part = u32::try_from(size - position).unwrap_or(PART).min(PART);
                let bytes = ask(Part { index, position: Some(position), size: part })?;
                if bytes.is_empty() || bytes.len() > part as usize {
                    bail!("{} ended too early", told.name);
                }
                file.write_all(&bytes)?;
                position += bytes.len() as u64;
                total += bytes.len() as u64;
                came(total);
            }
            if let Some(at) = told.last_write_time.and_then(time) {
                // Only for how it looks in a list.
                let _ = file.set_modified(at);
            }
        }
        Ok(roots)
    }
}

fn is_folder(told: &FileDescriptor) -> bool {
    told.attributes.is_some_and(|it| it.contains(Attributes::DIRECTORY))
}

/// The name for a file here, which can neither lead out of its folder nor mean a device.
fn fitting(name: &str, windows: bool) -> String {
    let is_bad = |it: char| {
        it.is_control()
            || matches!(it, '/' | '\\')
            || windows && matches!(it, '<' | '>' | ':' | '"' | '|' | '?' | '*')
    };
    let mut name = name.replace(is_bad, "_");
    if windows {
        name.truncate(name.trim_end_matches(['.', ' ']).len());
    }
    let is_device = windows && is_windows_device_name(&name);
    if name.is_empty() || name == "." || name == ".." || is_device { format!("_{name}") } else { name }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(index: i32, position: Option<u64>, size: u32) -> FileContentsRequest {
        let flags = if position.is_some() { Wanted::RANGE } else { Wanted::SIZE };
        let position = position.unwrap_or_default();
        FileContentsRequest { stream_id: 7, index, flags, position, requested_size: size, data_id: None }
    }

    /// Fetches what was listed, as if the other computer had copied it.
    fn over(
        listing: &Listing,
        told: Vec<FileDescriptor>,
        into: &Path,
    ) -> anyhow::Result<(Vec<PathBuf>, u64)> {
        let mut last = 0;
        let ask = |it: Part| {
            let answer = listing.answer(&asked(it.index, it.position, it.size));
            ensure!(!answer.is_error(), "refused");
            Ok(answer.data().to_vec())
        };
        let roots = Found { told, lock: None }.fetch(into, ask, |it| last = it)?;
        Ok((roots, last))
    }

    #[test]
    fn files_and_folders_arrive_as_they_were() {
        let (from, to) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let large: Vec<u8> = (0..PART * 2 + 5).map(|it| it as u8).collect();
        fs::create_dir_all(from.path().join("Bilder/leer")).unwrap();
        fs::write(from.path().join("Bilder/groß.bin"), &large).unwrap();
        fs::write(from.path().join("note.txt"), "").unwrap();
        let listing = Listing::of(&[from.path().join("Bilder"), from.path().join("note.txt")]);
        let mut told = listing.told.clone();
        let offer = Found { told: told.clone(), lock: None }.offer();
        assert_eq!(offer, Offer { files: 2, bytes: large.len() as u64, is_sure: true });
        // Not everybody says how large a file is.
        told.iter_mut().for_each(|it| it.file_size = None);
        let (roots, came) = over(&listing, told, to.path()).unwrap();
        assert_eq!(roots, ["Bilder", "note.txt"].map(|it| to.path().join(it)));
        assert_eq!(came, large.len() as u64);
        assert!(fs::read(to.path().join("Bilder/groß.bin")).unwrap() == large);
        assert!(to.path().join("Bilder/leer").is_dir());
        assert_eq!(fs::read(to.path().join("note.txt")).unwrap(), b"");
        let changed = |it: &Path| fs::metadata(it.join("note.txt")).unwrap().modified().ok().and_then(ticks);
        assert_eq!(changed(to.path()), changed(from.path()));
    }

    #[test]
    fn only_what_was_copied_can_be_read() {
        let from = tempfile::tempdir().unwrap();
        fs::write(from.path().join("a.txt"), "hello").unwrap();
        let listing = Listing::of(&[from.path().join("a.txt"), from.path().join("gone.txt")]);
        assert_eq!(listing.told.len(), 1);
        assert_eq!(listing.answer(&asked(0, Some(1), 3)).data(), b"ell");
        assert_eq!(listing.answer(&asked(0, None, 8)).data_as_size().unwrap(), 5);
        for index in [1, -1] {
            assert!(listing.answer(&asked(index, Some(0), 3)).is_error());
        }
        assert!(listing.answer(&asked(0, Some(0), LARGEST_PART + 1)).is_error());
    }

    #[test]
    fn a_name_stays_in_its_folder() {
        let names = ["a:b?.txt", "NUL.txt", "..", "end. ", "Grüße.txt"];
        assert_eq!(names.map(|it| fitting(it, true)), ["a_b_.txt", "_NUL.txt", "_", "end", "Grüße.txt"]);
        assert_eq!(names.map(|it| fitting(it, false)), ["a:b?.txt", "NUL.txt", "_..", "end. ", "Grüße.txt"]);
        assert_eq!(fitting("a/../b", false), "a_.._b");
        let to = tempfile::tempdir().unwrap();
        let told = vec![FileDescriptor::new("x").with_relative_path("..\\..").with_file_size(0)];
        let (roots, _) = over(&Listing::default(), told, to.path()).unwrap();
        assert!(roots[0].starts_with(to.path()) && roots[0].is_dir());
    }

    #[test]
    fn two_of_one_name_are_not_written_over_each_other() {
        let to = tempfile::tempdir().unwrap();
        let told = vec![FileDescriptor::new("x").with_file_size(0); 2];
        assert!(over(&Listing::default(), told, to.path()).is_err());
    }

    #[test]
    fn times_go_over_and_back() {
        let at = UNIX_EPOCH + Duration::new(1_800_000_000, 1_234_500);
        assert_eq!(ticks(at).and_then(time), Some(at));
        assert_eq!(time(0), None);
    }
}
