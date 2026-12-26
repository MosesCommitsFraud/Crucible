//! Copies of the database, for when a new version or the drive damages it.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use crucible_client::Profile;
use crucible_proto::Time;

/// How many of each kind stay.
const DAYS: usize = 3;
const UPGRADES: usize = 1;
/// A daemon that starts often does not make one each time.
const DAY: Time = 20 * 60 * 60 * 1000;

const DAILY: &str = "daily";
const UPGRADE: &str = "upgrade";

/// One copy, and when it was made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Backup {
    pub at: Time,
    pub path: PathBuf,
    kind: String,
}

/// The latest first.
pub fn all(profile: &Profile) -> Vec<Backup> {
    let entries = std::fs::read_dir(profile.backups()).into_iter().flatten().flatten();
    let mut found: Vec<Backup> = entries
        .filter_map(|entry| {
            let path = entry.path();
            let (kind, at) = path.file_name()?.to_str()?.strip_suffix(".db")?.split_once('-')?;
            let known = [DAILY, UPGRADE].contains(&kind) && path.is_file();
            known.then_some(Backup { at: at.parse().ok()?, kind: kind.into(), path: path.clone() })
        })
        .collect();
    found.sort_by_key(|it| std::cmp::Reverse(it.at));
    found
}

/// Those that can take the place of the database.
pub fn usable(profile: &Profile) -> Vec<Time> {
    let usable = all(profile).into_iter().filter(|it| crucible_store::is_usable(&it.path));
    usable.map(|it| it.at).collect()
}

/// Puts a copy in the place of the database, or nothing. Whatever happens on the way, either the damaged one or the
/// copy is there, and the damaged one stays next to the backups in any case.
pub fn restore(profile: &Profile, backup: Option<Time>) -> Result<()> {
    let (database, folder) = (profile.database(), profile.backups());
    let fresh = database.with_extension("new");
    // Left there by an attempt that failed.
    let _ = std::fs::remove_file(&fresh);
    match backup {
        Some(at) => {
            let backup =
                all(profile).into_iter().find(|it| it.at == at).context("there is no such backup")?;
            crucible_store::back_up(&backup.path, &fresh)?;
        }
        None => drop(crucible_store::Store::open(&fresh)?),
    }
    create(&folder)?;
    let kept = folder.join(format!("damaged-{}.db", crate::engine::now()));
    let beside = |path: &Path, ending: &str| {
        let mut name = path.as_os_str().to_owned();
        name.push(ending);
        PathBuf::from(name)
    };
    let logs = ["-wal", "-shm"].map(|it| (beside(&database, it), beside(&kept, it)));
    std::fs::copy(&database, &kept).with_context(|| format!("could not keep {}", database.display()))?;
    for (log, kept) in logs.iter().filter(|(log, _)| log.exists()) {
        std::fs::copy(log, kept)?;
    }
    // They belong to the damaged one and would be applied to the copy.
    for (log, _) in logs.iter().filter(|(log, _)| log.exists()) {
        std::fs::remove_file(log)?;
    }
    std::fs::rename(&fresh, &database)
        .with_context(|| format!("could not replace {}", database.display()))?;
    log::warn!("the damaged database is kept as {}", kept.display());
    Ok(())
}

/// A new version may change the database in a way that the old one does not understand. Without a copy, it does not.
pub fn before_upgrade(profile: &Profile) -> Result<()> {
    if let Some(schema) = crucible_store::outdated(&profile.database())? {
        make(profile, UPGRADE, UPGRADES, crate::engine::now())?;
        log::info!("the database has schema {schema} and was backed up before that changes");
    }
    Ok(())
}

pub fn daily(profile: &Profile, now: Time) {
    let latest = all(profile).into_iter().find(|it| it.kind == DAILY);
    if latest.is_some_and(|it| now.saturating_sub(it.at) < DAY) {
        return;
    }
    if let Err(error) = make(profile, DAILY, DAYS, now) {
        log::warn!("the database was not backed up: {error:#}");
    }
}

fn make(profile: &Profile, kind: &str, most: usize, now: Time) -> Result<()> {
    let (database, folder) = (profile.database(), profile.backups());
    create(&folder)?;
    // With some room left, so that the copy is not what fills the drive.
    let needed = std::fs::metadata(&database)?.len().saturating_mul(2);
    let free = crucible_disk::free(&folder).unwrap_or(u64::MAX);
    anyhow::ensure!(free > needed, "only {} MB are free", free / 1_000_000);
    crucible_store::back_up(&database, &folder.join(format!("{kind}-{now}.db")))?;
    for old in all(profile).into_iter().filter(|it| it.kind == kind).skip(most) {
        std::fs::remove_file(old.path)?;
    }
    Ok(())
}

fn create(folder: &Path) -> Result<()> {
    std::fs::create_dir_all(folder).with_context(|| format!("could not create {}", folder.display()))
}

#[cfg(test)]
mod tests {
    use crucible_store::Store;

    use super::*;

    #[test]
    fn the_latest_days_are_kept() {
        let dir = tempfile::tempdir().unwrap();
        let profile = Profile::new(dir.path());
        daily(&profile, DAY);
        assert_eq!(all(&profile), [], "there is nothing yet");

        let store = Store::open(&profile.database()).unwrap();
        let times = |profile: &Profile| all(profile).iter().map(|it| it.at).collect::<Vec<_>>();
        for (now, kept) in [(1, 1), (DAY, 1), (DAY + 1, 2), (3 * DAY, 3), (5 * DAY, 3)] {
            daily(&profile, now);
            assert_eq!(times(&profile).len(), kept, "{now}");
        }
        assert_eq!(times(&profile), [5 * DAY, 3 * DAY, DAY + 1]);
        assert_eq!(Store::open(&all(&profile)[0].path).unwrap().load().unwrap(), store.load().unwrap());

        // Nothing changes for a database that is up to date.
        before_upgrade(&profile).unwrap();
        assert_eq!(times(&profile).len(), 3);
        make(&profile, UPGRADE, UPGRADES, 7).unwrap();
        make(&profile, UPGRADE, UPGRADES, 8).unwrap();
        assert_eq!(times(&profile), [5 * DAY, 3 * DAY, DAY + 1, 8]);
    }

    #[test]
    fn an_empty_database_is_empty_after_an_attempt_that_failed() {
        let dir = tempfile::tempdir().unwrap();
        let profile = Profile::new(dir.path());
        std::fs::write(profile.database(), "damaged").unwrap();
        std::fs::write(profile.database().with_extension("new"), "left").unwrap();
        restore(&profile, None).unwrap();
        assert_eq!(
            Store::open(&profile.database()).unwrap().load().unwrap(),
            crucible_core::State::default()
        );
    }
}
