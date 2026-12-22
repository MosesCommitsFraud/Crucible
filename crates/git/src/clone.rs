//! New repositories: copies of those on a server, and empty ones.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use tokio::io::{AsyncReadExt, BufReader};

use crate::{Refusal, done, git, run, text};

/// Copies the repository at `address` to `folder`, which must not exist yet, and reports how far it is, in
/// percent. Folders above it that are missing are made. Ends early once `stop` does. What is not whole does not
/// stay.
pub async fn clone(
    address: &str,
    folder: &Path,
    report: impl FnMut(u8),
    stop: impl Future<Output = ()>,
) -> Result<()> {
    let address = address.trim();
    ensure!(!address.is_empty(), "there is no address");
    let made = make_above(folder)?;
    let copied = copy(address, folder, report, stop).await;
    if copied.is_err() {
        // Only as far as nobody else put something there.
        let _ = made.iter().try_for_each(std::fs::remove_dir);
    }
    copied
}

/// The folders above this one that were missing, the innermost first.
fn make_above(folder: &Path) -> Result<Vec<PathBuf>> {
    ensure!(folder.is_absolute(), "the folder needs a full path");
    let missing = folder.ancestors().skip(1).take_while(|it| !it.exists());
    let missing: Vec<_> = missing.map(Path::to_owned).collect();
    if let Some(parent) = missing.first() {
        std::fs::create_dir_all(parent).map_err(|_| Refusal::NoFolder)?;
    }
    Ok(missing)
}

async fn copy(
    address: &str,
    folder: &Path,
    mut report: impl FnMut(u8),
    stop: impl Future<Output = ()>,
) -> Result<()> {
    let parent = made_in(folder)?;
    let mut command = git(parent);
    command
        .args(["clone", "--progress", "--"])
        .arg(address)
        .arg(folder)
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let mut running = command.spawn().context("could not run git")?;
    let mut said = BufReader::new(running.stderr.take().context("git says nothing")?);
    let reading = async {
        let (mut line, mut last) = (Vec::new(), Vec::new());
        // It writes over its own line, so not every line ends like one.
        while let Ok(byte) = said.read_u8().await {
            if !matches!(byte, b'\r' | b'\n') {
                line.push(byte);
                continue;
            }
            let read = text(&line);
            line.clear();
            match percent(&read) {
                Some(percent) => report(percent),
                None if read.starts_with("fatal:") || read.starts_with("error:") => last.push(read),
                None => {}
            }
        }
        last
    };
    let ended = tokio::select! {
        said = reading => Some((said, running.wait().await?)),
        () = stop => None,
    };
    let Some((said, status)) = ended else {
        running.kill().await?;
        remove(folder).await?;
        return Err(Refusal::Stopped.into());
    };
    if !status.success() {
        // Git has tidied up itself, unless it was ended from outside.
        remove(folder).await?;
        if said.is_empty() { bail!("git failed: {status}") } else { bail!("git: {}", said.join("\n")) }
    }
    Ok(())
}

/// How long a server may take to say whether it has a repository.
const PATIENCE: Duration = Duration::from_secs(30);

/// Whether the repository at `address` could be copied: it is there, and the user may read it.
pub async fn reach(address: &str) -> Result<()> {
    let address = address.trim();
    ensure!(!address.is_empty(), "there is no address");
    // Outside of any repository, or the address could be the name of a remote there.
    let folder = std::env::temp_dir();
    let asked = run(&folder, ["ls-remote", "--quiet", "--", address, "HEAD"]);
    done(tokio::time::timeout(PATIENCE, asked).await.context("the server takes too long")??)
}

/// Makes `folder` with an empty repository in it.
pub async fn create(folder: &Path) -> Result<()> {
    made_in(folder)?;
    std::fs::create_dir(folder).context("could not make the folder")?;
    let made = match run(folder, ["init", "--quiet"]).await {
        Ok(output) => done(output),
        Err(error) => Err(error),
    };
    if made.is_err() {
        remove(folder).await?;
    }
    made
}

/// Makes a repository of a folder that is there, without a commit.
pub async fn init(folder: &Path) -> Result<()> {
    ensure!(folder.is_dir(), Refusal::NoFolder);
    done(run(folder, ["init", "--quiet"]).await?)
}

/// The folder that a new one will be in.
fn made_in(folder: &Path) -> Result<&Path> {
    ensure!(folder.is_absolute(), "the folder needs a full path");
    // Also a link that leads nowhere counts.
    if folder.symlink_metadata().is_ok() {
        return Err(Refusal::Taken.into());
    }
    let parent = folder.parent().filter(|it| it.is_dir());
    parent.ok_or_else(|| Refusal::NoFolder.into())
}

/// How far Git is with the whole, from what it says about one part of it.
fn percent(said: &str) -> Option<u8> {
    let (part, rest) = said.split_once(':')?;
    // What comes first takes the longest.
    let (from, to) = match part.trim() {
        "Receiving objects" => (0, 80),
        "Resolving deltas" => (80, 95),
        "Updating files" => (95, 100),
        _ => return None,
    };
    let done: u32 = rest.trim().split_once('%')?.0.trim().parse().ok()?;
    u8::try_from(from + (to - from) * done.min(100) / 100).ok()
}

/// Deletes what is left. Helpers of Git may still write for a moment after it has ended.
pub(crate) async fn remove(folder: &Path) -> Result<()> {
    let mut kept = String::new();
    for pause in [0, 50, 200, 1000] {
        tokio::time::sleep(Duration::from_millis(pause)).await;
        match std::fs::remove_dir_all(folder) {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
            Err(error) => kept = format!(": {error}"),
        }
    }
    ensure!(!folder.exists(), "could not delete {}{kept}", folder.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::repository_in;

    #[tokio::test]
    async fn a_clone_is_whole_or_gone() {
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (dir.path().join("from"), dir.path().join("to"));
        std::fs::create_dir(&from).unwrap();
        repository_in(&from).await;
        let address = from.to_str().unwrap();
        let never = std::future::pending::<()>;

        clone(address, &to, |_| {}, never()).await.unwrap();
        assert_eq!(std::fs::read_to_string(to.join("file")).unwrap(), "one");
        let again = clone(address, &to, |_| {}, never()).await.unwrap_err();
        assert!(matches!(again.downcast_ref(), Some(Refusal::Taken)));
        assert!(to.join("file").exists());

        let other = dir.path().join("other");
        let missing = dir.path().join("missing");
        reach(address).await.unwrap();
        assert!(reach(missing.to_str().unwrap()).await.is_err() && reach(" ").await.is_err());
        let failed = clone(missing.to_str().unwrap(), &other, |_| {}, never()).await.unwrap_err();
        assert!(failed.to_string().contains("git: fatal:"), "{failed:#}");
        assert!(!other.exists());
        let stopped = clone(address, &other, |_| {}, async {}).await.unwrap_err();
        assert!(matches!(stopped.downcast_ref(), Some(Refusal::Stopped)));
        assert!(!other.exists());
        // Not an option, whatever it looks like.
        assert!(clone("--upload-pack=touch x", &other, |_| {}, never()).await.is_err());

        // What is missing above it is made, and does not stay without it.
        let deep = missing.join("more/deep");
        assert!(clone(address, &deep, |_| {}, async {}).await.is_err());
        assert!(!missing.exists());
        clone(address, &deep, |_| {}, never()).await.unwrap();
        assert!(deep.join("file").exists());
        let below_a_file = to.join("file/deep");
        let nowhere = clone(address, &below_a_file, |_| {}, never()).await.unwrap_err();
        assert!(matches!(nowhere.downcast_ref(), Some(Refusal::NoFolder)));
    }

    #[tokio::test]
    async fn a_new_repository_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("new");
        create(&folder).await.unwrap();
        assert!(crate::in_repository(&folder));
        assert!(matches!(create(&folder).await.unwrap_err().downcast_ref(), Some(Refusal::Taken)));
    }

    #[test]
    fn every_part_of_a_clone_counts_for_the_whole() {
        assert_eq!(percent("Receiving objects:   0% (1/321)"), Some(0));
        assert_eq!(percent("Receiving objects:  50% (160/321), 1.2 MiB | 2 MiB/s"), Some(40));
        assert_eq!(percent("Resolving deltas: 100% (9/9), done."), Some(95));
        assert_eq!(percent("Updating files: 100% (9/9), done."), Some(100));
        assert_eq!(percent("remote: Counting objects: 100% (9/9), done."), None);
        assert_eq!(percent("Cloning into 'to'..."), None);
    }
}
