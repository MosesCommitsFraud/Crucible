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
    assert_eq!(reason(dir.path(), &target), "not made by Cargo or a package manager");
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
fn parts_of_a_build_folder_go_alone() {
    let (dir, target) = project();
    cargo_made(&target);
    let part = |place: &str, own: bool| {
        let folder = target.join(place);
        fs::create_dir_all(folder.join("debug")).unwrap();
        let profile = if own { folder.join("debug") } else { folder.clone() };
        fs::write(profile.join(LOCK), "").unwrap();
        if own {
            cargo_made(&folder);
        }
        folder
    };
    let (debug, alt, deep) = (part("debug", false), part("alt", true), part("some/other", true));
    fs::create_dir_all(target.join("notes")).unwrap();
    assert_eq!(parts(&target), [alt.clone(), debug.clone(), deep.clone()]);
    assert!(parts(dir.path()).is_empty());

    // A build in one of them keeps only that one, and the whole.
    let lock = File::create(deep.join("debug").join(LOCK)).unwrap();
    lock.lock().unwrap();
    for busy in [&deep, &target] {
        assert_eq!(reason(dir.path(), busy), "a build is running");
    }
    for free in [&debug, &alt] {
        delete(dir.path(), free).unwrap();
        assert!(!free.exists() && target.exists());
    }
    // Whatever else lies in there does not go alone.
    assert_eq!(reason(dir.path(), &target.join("notes")), "not made by Cargo or a package manager");
    fs::create_dir_all(dir.path().join("mine")).unwrap();
    fs::write(dir.path().join("mine").join(LOCK), "").unwrap();
    assert_eq!(reason(dir.path(), &dir.path().join("mine")), "not made by Cargo or a package manager");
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
fn what_was_measured_already_does_not_count_again() {
    let (_dir, owner) = project();
    let target = owner.join("sub/target");
    fs::create_dir_all(&target).unwrap();
    cargo_made(&target);
    let (all, inside) = (size(&owner).bytes, size(&target).bytes);
    assert!(inside > 0);
    assert_eq!(size_without(&owner, &[target]).bytes, all - inside);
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

#[test]
fn installed_packages_are_known_by_what_installed_them() {
    let (dir, _) = project();
    let root = dir.path();
    let packages = root.join("app/node_modules");
    fs::create_dir_all(packages.join("some/node_modules")).unwrap();
    fs::write(packages.join("some/index.js"), "").unwrap();
    let found = || build_folders(root);
    assert!(found().is_empty());
    fs::write(packages.join(".package-lock.json"), "{}").unwrap();
    fs::write(root.join("app/package.json"), "{}").unwrap();
    // Without the project's own lock file, nobody knows whether the same would come back.
    assert!(found().is_empty());
    assert_eq!(reason(root, &packages), "not made by Cargo or a package manager");
    fs::write(root.join("app/pnpm-lock.yaml"), "").unwrap();
    assert!(found().is_empty());
    fs::write(root.join("app/package-lock.json"), "{}").unwrap();
    assert_eq!(found(), [packages.as_path()]);

    // What was written after the installation is somebody's work, unless it is a cache.
    let later = SystemTime::now() + std::time::Duration::from_secs(60);
    let write = |path: &str| {
        fs::create_dir_all(packages.join(path).parent().unwrap()).unwrap();
        let file = File::create(packages.join(path)).unwrap();
        file.set_modified(later).unwrap();
    };
    assert!(!changed(&packages));
    write(".cache/tool/data");
    assert!(!changed(&packages));
    write("some/index.js");
    assert!(changed(&packages));
    delete(root, &packages).unwrap();
    assert!(!packages.exists() && root.join("app/package.json").exists());
}
