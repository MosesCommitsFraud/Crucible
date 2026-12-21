//! A worktree packed up on one computer and unpacked on another: its commits and what is not committed. What Git
//! ignores, such as `.env`, stays where it is.

use std::ffi::OsStr;
use std::io::Write;
use std::path::Path;

use anyhow::{Context, Result, bail, ensure};

use crate::{Refusal, add_worktree, done, fetch, run, text, uncommitted};

/// What another computer needs to go on where a worktree is now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Packed {
    /// A commit that the other computer most likely has: where the work began, as far as a server knows it. Empty if
    /// the bundle has all of the history.
    pub base: String,
    /// The last commit.
    pub head: String,
    /// `git bundle` of the commits after `base`. Empty if there are none.
    pub bundle: Vec<u8>,
    /// What is not committed, as a binary patch against `head`.
    pub patch: Vec<u8>,
    pub commits: u32,
    /// Every file that differs from `base`, committed or not.
    pub files: Vec<String>,
}

impl Packed {
    /// Of everything that is moved, so the other side can tell that it arrived as it left. Git counts it.
    pub async fn sum(&self) -> Result<String> {
        let dir = tempfile::tempdir().context("could not make a temporary folder")?;
        let file = dir.path().join("parcel");
        let mut all = Vec::new();
        for part in [self.base.as_bytes(), self.head.as_bytes(), &self.bundle, &self.patch] {
            all.extend((part.len() as u64).to_le_bytes());
            all.extend(part);
        }
        std::fs::write(&file, all).context("could not write the parcel")?;
        let output = run(dir.path(), ["hash-object".as_ref(), file.as_os_str()]).await?;
        let sum = text(&output.stdout);
        done(output)?;
        Ok(sum)
    }
}

/// Packs the worktree in `folder`. `base` is the branch it started from, if it is known.
pub async fn pack(folder: &Path, base: Option<&str>) -> Result<Packed> {
    let head = text(&run(folder, ["rev-parse", "--verify", "HEAD^{commit}"]).await?.stdout);
    ensure!(!head.is_empty(), "there is no commit yet");
    let base = known_start(folder, base).await?;
    let range = if base.is_empty() { head.clone() } else { format!("{base}..{head}") };
    let commits = text(&run(folder, ["rev-list", "--count", &range]).await?.stdout).parse().unwrap_or(0);
    let bundle = if commits == 0 { Vec::new() } else { bundle(folder, &base).await? };
    let patch = uncommitted(folder).await?;
    let files = changed(folder, if base.is_empty() { None } else { Some(&base) }).await?;
    Ok(Packed { base, head, bundle, patch, commits, files })
}

/// Where the work began, as far as a server knows it: the upstream, the branch it started from, or what the server
/// is on. Empty if the repository was never on a server.
async fn known_start(folder: &Path, base: Option<&str>) -> Result<String> {
    let mut candidates = vec!["@{upstream}".to_owned()];
    candidates.extend(base.map(|it| format!("origin/{it}")));
    candidates.push("origin/HEAD".into());
    for candidate in candidates {
        let found = run(folder, ["merge-base", "HEAD", &candidate]).await?;
        if found.status.success() {
            return Ok(text(&found.stdout));
        }
    }
    Ok(String::new())
}

async fn bundle(folder: &Path, base: &str) -> Result<Vec<u8>> {
    let dir = tempfile::tempdir().context("could not make a temporary folder")?;
    let file = dir.path().join("work.bundle");
    let mut arguments: Vec<&OsStr> = ["bundle", "create", "--quiet"].map(OsStr::new).into();
    arguments.extend([file.as_os_str(), "HEAD".as_ref()]);
    let not = format!("^{base}");
    if !base.is_empty() {
        arguments.push(not.as_ref());
    }
    done(run(folder, arguments).await?)?;
    std::fs::read(&file).context("could not read the bundle")
}

async fn changed(folder: &Path, base: Option<&str>) -> Result<Vec<String>> {
    let scratch = crate::Scratch::new(folder).await?.without_a_trace().await?;
    scratch.add().await?;
    // Against the empty tree when everything is new.
    let empty = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";
    let output = scratch
        .run(&["diff", "--cached", "--name-only", "--no-renames", "-z", base.unwrap_or(empty)])
        .await?;
    let names = output.stdout.split(|it| *it == 0).filter(|it| !it.is_empty());
    let names = names.map(|it| String::from_utf8_lossy(it).into_owned()).collect();
    done(output)?;
    Ok(names)
}

/// Checks the packed work out in `folder`, a new worktree of `repository` on the new branch `branch`, with the files
/// as they were. Asks the server for `base` if it is not there yet.
pub async fn unpack(repository: &Path, folder: &Path, branch: &str, packed: &Packed) -> Result<()> {
    let has = async |commit: &str| -> Result<bool> {
        Ok(run(repository, ["cat-file", "-e", &format!("{commit}^{{commit}}")]).await?.status.success())
    };
    if !packed.base.is_empty() && !has(&packed.base).await? {
        // The server may have it, even if this clone has not seen it yet.
        let _ = fetch(repository).await;
        ensure!(has(&packed.base).await?, Refusal::NoStart);
    }
    let start = if packed.bundle.is_empty() {
        packed.head.clone()
    } else {
        let mut file = tempfile::NamedTempFile::new().context("could not make a temporary file")?;
        file.write_all(&packed.bundle)?;
        file.flush()?;
        let mut arguments: Vec<&OsStr> = ["fetch", "--quiet", "--no-tags"].map(OsStr::new).into();
        arguments.extend([file.path().as_os_str(), "HEAD".as_ref()]);
        done(run(repository, arguments).await?)?;
        let fetched = text(&run(repository, ["rev-parse", "--verify", "FETCH_HEAD^{commit}"]).await?.stdout);
        ensure!(fetched == packed.head, "the bundle does not end at {}", packed.head);
        fetched
    };
    if run(repository, ["show-ref", "--verify", "--quiet", &format!("refs/heads/{branch}")])
        .await?
        .status
        .success()
    {
        bail!(Refusal::Taken);
    }
    add_worktree(repository, folder, branch, Some(&start)).await?;
    if packed.patch.is_empty() {
        return Ok(());
    }
    let mut file = tempfile::NamedTempFile::new().context("could not make a temporary file")?;
    file.write_all(&packed.patch)?;
    file.flush()?;
    let apply = ["apply", "--whitespace=nowarn", "--"].map(OsStr::new);
    let applied = run(folder, apply.into_iter().chain([file.path().as_os_str()])).await?;
    ensure!(applied.status.success(), Refusal::NoFit);
    Ok(())
}
