use tempfile::TempDir;

use super::*;

/// A repository with a folder that is merely named like a build folder.
fn project() -> (TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("target");
    fs::create_dir_all(target.join("debug")).unwrap();
    git(dir.path(), &["init", "--quiet"]);
    (dir, target)
}

fn git(folder: &Path, arguments: &[&str]) {
    assert!(Command::new("git").arg("-C").arg(folder).args(arguments).status().unwrap().success());
}

fn cargo_made(target: &Path) {
    fs::write(target.join("CACHEDIR.TAG"), format!("{CACHE_TAG}\n")).unwrap();
    fs::write(target.join(".rustc_info.json"), "{}").unwrap();
}

fn reason(owner: &Path, target: &Path) -> String {
    let reason = check(owner, target).unwrap_err().to_string();
    assert_eq!(delete(owner, target).unwrap_err().to_string(), reason);
    assert!(target.exists());
    reason
}

#[test]
fn a_folder_merely_named_target_is_kept() {
    let (dir, target) = project();
    fs::write(target.join("notes.txt"), "mine").unwrap();
    assert!(build_folders(dir.path()).is_empty());
    assert_eq!(reason(dir.path(), &target), "not made by Cargo");
}

#[test]
fn only_the_build_folder_goes() {
    let (dir, target) = project();
    cargo_made(&target);
    fs::write(dir.path().join("main.rs"), "").unwrap();
    delete(dir.path(), &target).unwrap();
    assert!(!target.exists() && dir.path().join("main.rs").exists());
}

#[test]
fn tracked_files_and_running_builds_protect_the_folder() {
    let (dir, target) = project();
    cargo_made(&target);
    check(dir.path(), &target).unwrap();

    fs::create_dir_all(target.join("some-target/release")).unwrap();
    for place in ["debug", "some-target/release"] {
        let lock = File::create(target.join(place).join(".cargo-lock")).unwrap();
        lock.lock().unwrap();
        assert_eq!(reason(dir.path(), &target), "a build is running");
    }

    fs::write(target.join("kept.txt"), "mine").unwrap();
    git(dir.path(), &["add", "--force", "target/kept.txt"]);
    assert_eq!(reason(dir.path(), &target), "contains tracked files");
}

#[test]
fn the_folder_itself_and_others_are_out_of_reach() {
    let (dir, target) = project();
    cargo_made(&target);
    let (other, _) = project();
    assert_eq!(reason(other.path(), &target), "outside its worktree");
    assert_eq!(reason(&target, &target), "outside its worktree");
    assert_eq!(reason(&dir.path().join("target/debug"), &target), "outside its worktree");
}

#[cfg(unix)]
#[test]
fn links_are_neither_followed_nor_deleted() {
    let (dir, target) = project();
    cargo_made(&target);
    let real = dir.path().join("real");
    fs::rename(&target, &real).unwrap();
    std::os::unix::fs::symlink(&real, &target).unwrap();
    assert_eq!(reason(dir.path(), &target), "not a plain directory");
    assert_eq!(build_folders(dir.path()), [real.as_path()]);

    let (outside, theirs) = project();
    cargo_made(&theirs);
    std::os::unix::fs::symlink(outside.path(), dir.path().join("link")).unwrap();
    assert_eq!(reason(dir.path(), &dir.path().join("link/target")), "outside its worktree");
    assert_eq!(build_folders(dir.path()), [real.as_path()]);
}

#[test]
fn build_folders_are_found_wherever_they_are() {
    let (dir, target) = project();
    cargo_made(&target);
    for place in ["tools/other-name", "node_modules/some/target"] {
        let folder = dir.path().join(place);
        fs::create_dir_all(&folder).unwrap();
        cargo_made(&folder);
    }
    assert_eq!(build_folders(dir.path()), [target.clone(), dir.path().join("tools/other-name")]);
    assert_eq!(build_folders(&target), [target]);
}

#[test]
fn a_file_with_several_names_counts_once() {
    let (_dir, target) = project();
    fs::write(target.join("program"), vec![1; 100_000]).unwrap();
    let once = size(&target);
    assert!(once.bytes >= 100_000 && once.used.is_some() && !once.mounts);
    fs::hard_link(target.join("program"), target.join("debug/program")).unwrap();
    let expected = if cfg!(unix) { once.bytes } else { 2 * once.bytes };
    assert_eq!(size(&target).bytes, expected);
    assert_eq!(size(&target.join("none")), Size::default());
}
