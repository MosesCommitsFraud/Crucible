//! The folder with the engine and the model: downloading them, checking them and taking them away again.
//!
//! A file only gets its final name once its hash was right. So whatever has that name may be loaded.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256, Sha512};

use crate::catalog::{Catalog, HEADER, Hash, Part, VERSION};

/// What a server sent back.
pub struct Reply {
    pub status: u16,
    pub body: Box<dyn Read + Send>,
}

/// Reaches the network. The window brings the way it does so, tests one of their own.
pub trait Fetch: Send + Sync {
    /// Gets what is at `url`, beginning with byte `from`.
    fn get(&self, url: &str, from: u64) -> Result<Reply, String>;
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the download was cancelled")]
    Cancelled,
    /// Another window is at it.
    #[error("another window downloads it already")]
    Busy,
    #[error("{0}")]
    Network(String),
    #[error("{need} bytes are needed and {free} are free")]
    Space { need: u64, free: u64 },
    #[error("{0} is not what it should be")]
    Damaged(&'static str),
    #[error(transparent)]
    Disk(#[from] io::Error),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    Loaded {
        done: u64,
        total: u64,
    },
    /// Everything is there and is compared with its hash.
    Checking,
}

/// Failures in a row, without a single byte in between, after which it gives up.
const TRIES: u32 = 4;
/// The same once something came in: the network is there, and may only be gone for a minute or two.
const TRIES_LATER: u32 = 9;
/// The longest wait between two tries, in times of the first.
const LONGEST: u32 = 30;
/// How often progress is told.
const EVERY: Duration = Duration::from_millis(100);
/// Left free on the drive.
const SPARE: u64 = 200 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct Store {
    folder: PathBuf,
    catalog: Catalog,
    /// Before the second try. It doubles each time.
    patience: Duration,
}

impl Store {
    pub fn new(folder: PathBuf, catalog: Catalog) -> Self {
        Self { folder, catalog, patience: Duration::from_secs(1) }
    }

    pub fn engine(&self) -> PathBuf {
        self.folder.join(self.catalog.engine.folder)
    }

    pub fn library(&self) -> PathBuf {
        self.engine().join(self.catalog.engine.library)
    }

    pub fn model(&self) -> PathBuf {
        self.folder.join(self.catalog.model.file)
    }

    /// All that is downloaded.
    pub fn bytes(&self) -> u64 {
        self.catalog.bytes()
    }

    pub fn ready(&self) -> bool {
        self.library().is_file() && self.model_there()
    }

    /// What it takes on the drive, with what is left of a download that was not finished.
    pub fn size(&self) -> u64 {
        fn of(folder: &Path) -> u64 {
            let entries = fs::read_dir(folder).into_iter().flatten().flatten();
            entries
                .filter_map(|it| Some((it.path(), it.metadata().ok()?)))
                .map(|(path, meta)| if meta.is_dir() { of(&path) } else { meta.len() })
                .sum()
        }
        of(&self.folder)
    }

    /// Loads whatever is missing. A download that broke off goes on where it was.
    pub fn download(
        &self,
        fetch: &dyn Fetch,
        cancel: &AtomicBool,
        tell: &dyn Fn(Progress),
    ) -> Result<(), Error> {
        fs::create_dir_all(&self.folder)?;
        let _lock = self.lock()?;
        if self.ready() {
            return Ok(());
        }
        let Catalog { engine, model } = &self.catalog;
        let engine_there = self.library().is_file();
        let model_there = self.model_there();
        let mut left = Vec::new();
        let mut need = SPARE;
        if !engine_there {
            left.push(&engine.part);
            need += engine.unpacked;
        }
        if !model_there {
            left.push(model);
        }
        need += left.iter().map(|it| it.bytes - self.loaded(it)).sum::<u64>();
        let free = fs4::available_space(&self.folder)?;
        if free < need {
            return Err(Error::Space { need, free });
        }

        let total = left.iter().map(|it| it.bytes).sum();
        let mut before = 0;
        for part in &left {
            self.load(part, fetch, cancel, &|done| tell(Progress::Loaded { done: before + done, total }))?;
            before += part.bytes;
        }
        tell(Progress::Checking);
        for part in &left {
            self.check(part, cancel)?;
        }
        if !engine_there {
            self.unpack()?;
        }
        if !model_there {
            fs::rename(self.part(model), self.model())?;
        }
        Ok(())
    }

    /// Takes everything away. Whoever uses it has to have let go of it before.
    pub fn remove(&self) -> Result<(), Error> {
        if !self.folder.exists() {
            return Ok(());
        }
        let _lock = self.lock()?;
        for entry in fs::read_dir(&self.folder)? {
            let path = entry?.path();
            if path.file_name().is_some_and(|it| it == LOCK) {
                continue;
            }
            if path.is_dir() { fs::remove_dir_all(path)? } else { fs::remove_file(path)? }
        }
        Ok(())
    }

    fn model_there(&self) -> bool {
        fs::metadata(self.model()).is_ok_and(|it| it.len() == self.catalog.model.bytes)
    }

    fn lock(&self) -> Result<File, Error> {
        let file =
            OpenOptions::new().create(true).truncate(false).write(true).open(self.folder.join(LOCK))?;
        match file.try_lock() {
            Ok(()) => Ok(file),
            Err(fs::TryLockError::WouldBlock) => Err(Error::Busy),
            Err(fs::TryLockError::Error(error)) => Err(error.into()),
        }
    }

    fn part(&self, part: &Part) -> PathBuf {
        self.folder.join(format!("{}.part", part.file))
    }

    fn loaded(&self, part: &Part) -> u64 {
        fs::metadata(self.part(part)).map_or(0, |it| it.len()).min(part.bytes)
    }

    fn load(
        &self,
        part: &Part,
        fetch: &dyn Fetch,
        cancel: &AtomicBool,
        tell: &dyn Fn(u64),
    ) -> Result<(), Error> {
        // Not to append, as Windows does not let that make the file shorter.
        let mut file = OpenOptions::new().create(true).truncate(false).write(true).open(self.part(part))?;
        let mut done = file.metadata()?.len();
        if done > part.bytes {
            done = 0;
        }
        file.set_len(done)?;
        file.seek(SeekFrom::Start(done))?;
        let (mut failed, mut tries) = (0, TRIES);
        let mut told: Option<Instant> = None;
        let mut buffer = vec![0; 256 * 1024];
        tell(done);
        while done < part.bytes {
            let before = done;
            let mut problem = "the connection broke off".to_owned();
            match fetch.get(part.url, done) {
                Ok(mut reply) if matches!(reply.status, 200 | 206) => {
                    // Without 206 it begins from the start again.
                    if reply.status == 200 && done > 0 {
                        file.set_len(0)?;
                        file.rewind()?;
                        done = 0;
                    }
                    while done < part.bytes {
                        stop_if(cancel)?;
                        let room = buffer.len().min((part.bytes - done) as usize);
                        let read = match reply.body.read(&mut buffer[..room]) {
                            Ok(0) => break,
                            Ok(read) => read,
                            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                            Err(error) => {
                                problem = error.to_string();
                                break;
                            }
                        };
                        file.write_all(&buffer[..read])?;
                        done += read as u64;
                        if told.is_none_or(|it| it.elapsed() >= EVERY) {
                            told = Some(Instant::now());
                            tell(done);
                        }
                    }
                }
                Ok(reply) => problem = format!("HTTP {}", reply.status),
                Err(error) => problem = error,
            }
            if done == part.bytes {
                break;
            }
            if done > before {
                (failed, tries) = (0, TRIES_LATER);
            } else {
                failed += 1;
            }
            if failed == tries {
                return Err(Error::Network(problem));
            }
            let wait = Instant::now() + self.patience * 2u32.pow(failed).min(LONGEST);
            while Instant::now() < wait {
                stop_if(cancel)?;
                std::thread::sleep(self.patience.min(Duration::from_millis(50)));
            }
        }
        file.sync_all()?;
        tell(done);
        Ok(())
    }

    /// Compares what is on the drive, not what came in: that also covers what was there from before.
    fn check(&self, part: &Part, cancel: &AtomicBool) -> Result<(), Error> {
        let path = self.part(part);
        let found = match part.hash {
            Hash::Sha256(_) => hash::<Sha256>(&path, cancel)?,
            Hash::Sha512(_) => hash::<Sha512>(&path, cancel)?,
        };
        let (Hash::Sha256(right) | Hash::Sha512(right)) = part.hash;
        if found != right {
            fs::remove_file(path)?;
            return Err(Error::Damaged(part.file));
        }
        Ok(())
    }

    fn unpack(&self) -> Result<(), Error> {
        let engine = &self.catalog.engine;
        let archive = self.part(&engine.part);
        let fresh = self.folder.join(format!("{}.new", engine.folder));
        if fresh.exists() {
            fs::remove_dir_all(&fresh)?;
        }
        fs::create_dir_all(&fresh)?;
        let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(File::open(&archive)?));
        for entry in tar.entries()? {
            let mut entry = entry?;
            let path = entry.path()?.into_owned();
            let Ok(path) = path.strip_prefix("package") else { continue };
            let inside = path.components().all(|it| matches!(it, Component::Normal(_)));
            if !entry.header().entry_type().is_file() || !inside {
                return Err(Error::Damaged(engine.part.file));
            }
            let target = fresh.join(path);
            fs::create_dir_all(target.parent().unwrap_or(&fresh))?;
            io::copy(&mut entry, &mut File::create(target)?)?;
        }
        if !fresh.join(engine.library).is_file() || !contract(&fresh) {
            return Err(Error::Damaged(engine.part.file));
        }
        // What an older version of the program has left.
        for entry in fs::read_dir(&self.folder)?.flatten() {
            let name = entry.file_name();
            if name.to_string_lossy().starts_with("engine-") && entry.path().is_dir() && entry.path() != fresh
            {
                fs::remove_dir_all(entry.path())?;
            }
        }
        fs::rename(&fresh, self.engine())?;
        fs::remove_file(archive)?;
        Ok(())
    }
}

const LOCK: &str = "lock";

/// Whether the engine in this folder is the one this program was written for.
pub fn contract(engine: &Path) -> bool {
    #[derive(serde::Deserialize)]
    struct Contract {
        version: String,
        header_hash: String,
    }
    let read = fs::read(engine.join("contract.json")).ok();
    let contract = read.and_then(|it| serde_json::from_slice::<Contract>(&it).ok());
    contract.is_some_and(|it| it.version == VERSION && it.header_hash == HEADER)
}

fn stop_if(cancel: &AtomicBool) -> Result<(), Error> {
    if cancel.load(Ordering::Relaxed) { Err(Error::Cancelled) } else { Ok(()) }
}

fn hash<H: Digest>(path: &Path, cancel: &AtomicBool) -> Result<String, Error> {
    let mut file = File::open(path)?;
    let mut hash = H::new();
    let mut buffer = vec![0; 1024 * 1024];
    loop {
        stop_if(cancel)?;
        match file.read(&mut buffer)? {
            0 => break,
            read => hash.update(&buffer[..read]),
        }
    }
    Ok(hash.finalize().iter().map(|byte| format!("{byte:02x}")).collect())
}

#[cfg(test)]
mod tests;
