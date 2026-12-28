//! Keeps how the folder of a thread looks when a turn begins and when it ends, without holding up the turn for long.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};
use std::time::Duration;

use tokio::sync::{Mutex, Notify};
use tokio::time::timeout;

/// How long a message waits for that. It usually takes about a second. While builds run, each of the eight starts of Git
/// can take one by itself, and a turn that cannot be taken back is worse than one that begins late. A large repository
/// takes longer only once: Git goes on without anybody waiting for it, and knows the files the next time.
const PATIENCE: Duration = Duration::from_secs(30);

/// Says that it is too late to keep something, because the files may be changing already.
#[derive(Default)]
pub struct Late {
    is: Arc<AtomicBool>,
    said: Notify,
}

impl Late {
    fn now(&self) {
        self.is.store(true, Ordering::SeqCst);
        self.said.notify_one();
    }
}

/// Keeps how `folder` looks now under `name`, and says whether it did.
pub async fn keep(folder: &Path, name: &str, late: Arc<Late>) -> bool {
    let work = tokio::spawn({
        let (folder, name, late) = (folder.to_owned(), name.to_owned(), late.clone());
        async move { crucible_git::checkpoint_unless(&folder, &name, &late.is).await }
    });
    let kept = tokio::select! {
        kept = work => kept,
        () = late.said.notified() => return false,
    };
    match kept {
        Ok(Ok(kept)) => kept,
        Ok(Err(error)) => {
            log::warn!("no checkpoint {name}: {error:#}");
            false
        }
        Err(error) => {
            log::error!("no checkpoint {name}: {error}");
            false
        }
    }
}

/// Keeps it before a turn begins. `last` is what still keeps the end of the turn before while it holds `keeping`.
pub async fn keep_first(folder: PathBuf, name: String, keeping: &Mutex<()>, last: Weak<Late>) -> bool {
    keep_within(PATIENCE, &folder, &name, keeping, last).await
}

async fn keep_within(
    patience: Duration,
    folder: &Path,
    name: &str,
    keeping: &Mutex<()>,
    last: Weak<Late>,
) -> bool {
    let _held = match timeout(patience, keeping.lock()).await {
        Ok(held) => held,
        Err(_) => {
            let slow = last.upgrade();
            if let Some(last) = &slow {
                last.now();
            }
            // Something else, such as a commit, is waited for as long as it takes.
            let held = keeping.lock().await;
            if slow.is_some() {
                log::warn!("no checkpoint {name}: the one before takes too long");
                return false;
            }
            held
        }
    };
    let late = Arc::<Late>::default();
    let kept = timeout(patience, keep(folder, name, late.clone())).await;
    kept.unwrap_or_else(|_| {
        late.now();
        log::warn!("no checkpoint {name}: it takes too long");
        false
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn git(folder: &Path, arguments: &[&str]) {
        let status =
            std::process::Command::new("git").arg("-C").arg(folder).args(arguments).status().unwrap();
        assert!(status.success());
    }

    /// A repository that takes about two seconds to look at.
    fn slow(root: &Path) {
        for arguments in [
            &["init", "--quiet"][..],
            &["config", "user.name", "Test"],
            &["config", "user.email", "test@example.invalid"],
            &["config", "commit.gpgsign", "false"],
            &["commit", "--quiet", "--allow-empty", "--message", "first"],
            &["config", "filter.slow.clean", "sleep 2; cat"],
        ] {
            git(root, arguments);
        }
        std::fs::write(root.join(".gitattributes"), "big filter=slow\n").unwrap();
        std::fs::write(root.join("big"), "big").unwrap();
    }

    #[tokio::test]
    async fn a_turn_does_not_wait_long_and_the_next_one_finds_the_files_known() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        slow(root);
        let (keeping, name) = (Mutex::default(), "refs/crucible/a");
        assert!(!keep_within(Duration::from_millis(300), root, name, &keeping, Weak::new()).await);
        assert!(keeping.try_lock().is_ok());
        // It goes on, but only for what comes later.
        let known = || std::fs::read_dir(root.join(".git")).unwrap().flatten();
        while !known().any(|it| it.file_name().to_string_lossy().starts_with("crucible-index-")) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(!crucible_git::known(root, name).await.unwrap());
        let late = Arc::default();
        assert!(keep(root, name, late).await);
        assert!(crucible_git::known(root, name).await.unwrap());
    }

    #[tokio::test]
    async fn the_end_of_the_turn_before_is_given_up_if_it_takes_too_long() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_owned();
        slow(&root);
        let (keeping, late) = (Arc::new(Mutex::new(())), Arc::<Late>::default());
        let last = Arc::downgrade(&late);
        let held = keeping.clone().try_lock_owned().unwrap();
        let folder = root.clone();
        let end = tokio::spawn(async move {
            let kept = keep(&folder, "refs/crucible/end", late).await;
            drop(held);
            kept
        });
        assert!(!keep_within(Duration::from_millis(300), &root, "refs/crucible/a", &keeping, last).await);
        assert!(!end.await.unwrap());
    }
}
