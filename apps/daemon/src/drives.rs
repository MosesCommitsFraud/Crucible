//! The drives of this computer, and how full they are.

use std::path::Path;
use std::time::Duration;

use crucible_proto::strain::Drive;
use sysinfo::Disks;

/// A drive that does not answer is not waited for.
const PATIENCE: Duration = Duration::from_secs(2);
/// More are not told.
const MOST: usize = 16;

/// Those that stay in the computer. The one that holds `data` comes first.
pub async fn all(data: &Path) -> Vec<Drive> {
    let data = data.to_owned();
    let found = tokio::task::spawn_blocking(move || {
        let data = std::fs::canonicalize(&data).unwrap_or(data);
        let disks = Disks::new_with_refreshed_list().ok()?;
        let all = disks.iter().filter(|it| !it.is_removable() && it.total_space() > 0).map(|it| {
            let (free, total) = (it.available_space(), it.total_space());
            let at = it.mount_point().to_string_lossy().into_owned();
            (
                it.name().to_string_lossy().trim().to_owned(),
                Drive { at, label: None, free, total, own: false },
            )
        });
        Some(sorted(all, &data))
    });
    tokio::time::timeout(PATIENCE, found).await.ok().and_then(Result::ok).flatten().unwrap_or_default()
}

/// Each with its name. Linux names the device, which may be found at several places.
fn sorted(all: impl Iterator<Item = (String, Drive)>, data: &Path) -> Vec<Drive> {
    let linux = cfg!(target_os = "linux");
    let mut found: Vec<(String, Drive)> = Vec::new();
    for (name, mut drive) in all {
        // The other parts of its own drive are of no interest on macOS.
        if cfg!(target_os = "macos") && drive.at != "/" && !drive.at.starts_with("/Volumes/") {
            continue;
        }
        drive.label = Some(&name).filter(|it| !linux && !it.is_empty() && **it != drive.at).cloned();
        match found.iter_mut().find(|(known, _)| linux && *known == name) {
            Some((_, known)) if known.at.len() > drive.at.len() => *known = drive,
            Some(_) => {}
            None => found.push((name, drive)),
        }
    }
    let mut drives: Vec<Drive> = found.into_iter().map(|it| it.1).collect();
    let depth = |drive: &Drive| {
        let at = std::fs::canonicalize(&drive.at).unwrap_or_else(|_| (&drive.at).into());
        data.starts_with(&at).then(|| at.components().count())
    };
    if let Some(own) = drives.iter_mut().filter_map(|it| Some((depth(it)?, it))).max_by_key(|it| it.0) {
        own.1.own = true;
    }
    drives.sort_by(|a, b| (!a.own, &a.at).cmp(&(!b.own, &b.at)));
    drives.truncate(MOST);
    drives
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_drive_with_the_data_comes_first() {
        let folder = std::env::temp_dir();
        let drives = all(&folder).await;
        assert!(drives.iter().all(|it| it.free <= it.total && it.total > 0));
        assert!(drives.iter().skip(1).all(|it| !it.own));
        if cfg!(windows) {
            assert!(drives[0].own && drives[0].at.ends_with(":\\"), "{drives:?}");
        }
    }
}
