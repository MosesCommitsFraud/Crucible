#![allow(clippy::unwrap_used)]

use super::*;

pub(crate) async fn say(folder: &Path, arguments: &[&str]) -> String {
    let output = run(folder, arguments).await.unwrap();
    assert!(output.status.success(), "{}", text(&output.stderr));
    text(&output.stdout)
}

pub(crate) async fn repository_in(folder: &Path) {
    say(folder, &["init", "--quiet", "--initial-branch", "main"]).await;
    for (name, value) in [("user.name", "Test"), ("user.email", "test@example.invalid")] {
        say(folder, &["config", name, value]).await;
    }
    say(folder, &["config", "commit.gpgsign", "false"]).await;
    std::fs::write(folder.join("file"), "one").unwrap();
    say(folder, &["add", "file"]).await;
    say(folder, &["commit", "--quiet", "--message", "first"]).await;
}

#[tokio::test]
async fn folders_know_their_branch() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(repository(dir.path()).await.unwrap(), None);
    say(dir.path(), &["init", "--quiet", "--initial-branch", "main"]).await;
    // Nothing can branch off before the first commit.
    assert_eq!(repository(dir.path()).await.unwrap(), None);
    repository_in(dir.path()).await;
    assert_eq!(repository(dir.path()).await.unwrap().unwrap().branch.as_deref(), Some("main"));
    say(dir.path(), &["checkout", "--quiet", "--detach"]).await;
    assert_eq!(
        repository(dir.path()).await.unwrap(),
        Some(Repository {
            branch: None,
            branches: vec!["main".into()],
            servers: Vec::new(),
            usual: None,
            within: String::new()
        })
    );
}

#[tokio::test]
async fn ignored_files_are_found_without_what_is_in_ignored_folders() {
    let dir = tempfile::tempdir().unwrap();
    repository_in(dir.path()).await;
    let web = dir.path().join("web");
    std::fs::create_dir_all(web.join("node_modules/a")).unwrap();
    std::fs::write(dir.path().join(".gitignore"), ".env*\n*.log\nnode_modules/\n").unwrap();
    for name in [".env", "web/.env.local", "web/ü.log", "web/node_modules/a/.env", "web/new"] {
        std::fs::write(dir.path().join(name), "x").unwrap();
    }
    // Git looks only into folders that have something of the project.
    assert_eq!(ignored_files(dir.path()).await.unwrap(), [".env"]);
    say(dir.path(), &["add", "web/new"]).await;
    assert_eq!(ignored_files(dir.path()).await.unwrap(), [".env", "web/.env.local", "web/ü.log"]);
    // For a project that is only a part of the repository they are named from there.
    assert_eq!(ignored_files(&web).await.unwrap(), [".env.local", "ü.log"]);
}

#[tokio::test]
async fn a_worktree_keeps_its_branch_when_its_folder_is_gone() {
    let dir = tempfile::tempdir().unwrap();
    let (root, tree) = (dir.path().join("project"), dir.path().join("trees/one"));
    std::fs::create_dir(&root).unwrap();
    repository_in(&root).await;
    add_worktree(&root, &tree, "crucible/one", None).await.unwrap();
    assert_eq!(repository(&tree).await.unwrap().unwrap().branch.as_deref(), Some("crucible/one"));
    std::fs::write(tree.join("file"), "two").unwrap();
    say(&tree, &["commit", "--quiet", "--all", "--message", "second"]).await;
    assert_eq!(std::fs::read_to_string(root.join("file")).unwrap(), "one");

    std::fs::remove_dir_all(&tree).unwrap();
    add_worktree(&root, &tree, "crucible/one", None).await.unwrap();
    assert_eq!(std::fs::read_to_string(tree.join("file")).unwrap(), "two");
}

#[tokio::test]
async fn a_branch_in_use_and_a_folder_with_content_are_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("project");
    std::fs::create_dir(&root).unwrap();
    repository_in(&root).await;
    let error = add_worktree(&root, &dir.path().join("tree"), "main", None).await.unwrap_err();
    assert!(error.to_string().contains("already used"), "{error}");

    let full = dir.path().join("full");
    std::fs::create_dir(&full).unwrap();
    std::fs::write(full.join("mine"), "").unwrap();
    add_worktree(&root, &full, "other", None).await.unwrap_err();
    assert!(full.join("mine").exists());

    for name in ["--force", "a..b", ""] {
        add_worktree(&root, &dir.path().join("named"), name, None).await.unwrap_err();
    }
}

#[tokio::test]
async fn nothing_unsaved_is_removed_by_accident() {
    let dir = tempfile::tempdir().unwrap();
    let (root, tree) = (dir.path().join("project"), dir.path().join("tree"));
    std::fs::create_dir(&root).unwrap();
    repository_in(&root).await;
    std::fs::write(root.join(".gitignore"), ".env\n").unwrap();
    say(&root, &["add", ".gitignore"]).await;
    say(&root, &["commit", "--quiet", "--message", "ignore"]).await;

    add_worktree(&root, &tree, "work", None).await.unwrap();
    assert!(unsaved(&tree).await.unwrap().is_empty());
    for (file, content) in [("file", "changed"), ("new one", ""), (".env", "")] {
        std::fs::write(tree.join(file), content).unwrap();
    }
    let mut found = remove_worktree(&root, &tree, false).await.unwrap();
    found.sort();
    assert_eq!(found, [".env", "file", "new one"]);
    assert!(tree.join(".env").exists());
    assert!(remove_worktree(&root, &tree, true).await.unwrap().is_empty());
    assert!(!tree.exists());

    // A commit on no branch would be gone too, one on the branch stays.
    add_worktree(&root, &tree, "work", None).await.unwrap();
    say(&tree, &["commit", "--quiet", "--allow-empty", "--message", "kept"]).await;
    assert!(unsaved(&tree).await.unwrap().is_empty());
    say(&tree, &["checkout", "--quiet", "--detach"]).await;
    say(&tree, &["commit", "--quiet", "--allow-empty", "--message", "lost"]).await;
    let lost = format!("commit {}", say(&tree, &["rev-parse", "HEAD"]).await);
    assert_eq!(remove_worktree(&root, &tree, false).await.unwrap(), [lost]);
    assert!(tree.exists());
    // The project's own folder is no worktree that could be removed.
    remove_worktree(&root, &root, true).await.unwrap_err();
    assert!(root.join("file").exists());
}

/// Windows keeps the folder for as long as a program works in it.
#[cfg(windows)]
#[tokio::test]
async fn a_worktree_goes_as_a_whole_although_something_looks_at_it() {
    let dir = tempfile::tempdir().unwrap();
    let (root, tree) = (dir.path().join("project"), dir.path().join("tree"));
    std::fs::create_dir(&root).unwrap();
    repository_in(&root).await;
    add_worktree(&root, &tree, "work", None).await.unwrap();
    let mut looks = Command::new("ping");
    let mut looks =
        looks.args(["-n", "30", "127.0.0.1"]).current_dir(&tree).stdout(Stdio::null()).spawn().unwrap();
    let ends = async {
        let moment = std::time::Duration::from_millis(200);
        while tree.join(".git").exists() {
            tokio::time::sleep(moment / 20).await;
        }
        tokio::time::sleep(moment).await;
        looks.kill().await.unwrap();
    };
    let (removed, ()) = tokio::join!(remove_worktree(&root, &tree, false), ends);
    assert!(removed.unwrap().is_empty() && !tree.exists());
}

/// The same for what Git keeps about the worktree.
#[cfg(windows)]
#[tokio::test]
async fn a_worktree_goes_as_a_whole_although_something_reads_its_index() {
    use std::os::windows::fs::OpenOptionsExt;

    let dir = tempfile::tempdir().unwrap();
    let (root, tree) = (dir.path().join("project"), dir.path().join("tree"));
    std::fs::create_dir(&root).unwrap();
    repository_in(&root).await;
    add_worktree(&root, &tree, "work", None).await.unwrap();
    let known = git_dir(&tree).await.unwrap();
    assert_eq!(known.parent().unwrap().file_name().unwrap(), "worktrees");
    let index = std::fs::File::options().read(true).share_mode(1).open(known.join("index")).unwrap();
    let ends = async {
        while tree.exists() {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        drop(index);
    };
    let (removed, ()) = tokio::join!(remove_worktree(&root, &tree, false), ends);
    assert!(removed.unwrap().is_empty() && !tree.exists() && !known.exists());
}

#[tokio::test]
async fn changes_include_commits_and_new_files_and_leave_the_index_alone() {
    let dir = tempfile::tempdir().unwrap();
    let (root, tree) = (dir.path().join("project"), dir.path().join("tree"));
    std::fs::create_dir(&root).unwrap();
    repository_in(&root).await;
    // Settings that would change what a diff looks like.
    for (name, value) in [("diff.noprefix", "true"), ("color.ui", "always")] {
        say(&root, &["config", name, value]).await;
    }
    add_worktree(&root, &tree, "work", None).await.unwrap();
    let since = base(&tree, Some(&root), None, None).await.unwrap().commit;
    assert_eq!(changes(&tree, &since, 10_000, false).await.unwrap(), Changes::default());

    std::fs::write(tree.join("file"), "two").unwrap();
    say(&tree, &["commit", "--quiet", "--all", "--message", "second"]).await;
    std::fs::write(tree.join("größe"), "new").unwrap();
    // The project moves on, which is none of the thread's business.
    std::fs::write(root.join("other"), "").unwrap();
    say(&root, &["add", "other"]).await;
    say(&root, &["commit", "--quiet", "--message", "elsewhere"]).await;

    let since = base(&tree, Some(&root), None, None).await.unwrap().commit;
    let before = say(&tree, &["status", "--porcelain"]).await;
    let found = changes(&tree, &since, 10_000, false).await.unwrap();
    assert!(!found.cut);
    for part in ["diff --git a/file b/file", "+two", "b/größe", "+new"] {
        assert!(found.patch.contains(part), "{part} is missing in {}", found.patch);
    }
    assert!(!found.patch.contains("other"));
    assert_eq!(say(&tree, &["status", "--porcelain"]).await, before);

    // The unchanged lines are there too, unless that is too much.
    let lines =
        |change: &str| (1..=200).map(|it| format!("{it}\n")).collect::<String>().replace("100\n", change);
    std::fs::write(tree.join("long"), lines("100\n")).unwrap();
    say(&tree, &["add", "long"]).await;
    say(&tree, &["commit", "--quiet", "--message", "long"]).await;
    let long = say(&tree, &["rev-parse", "HEAD"]).await;
    std::fs::write(tree.join("long"), lines("hundred\n")).unwrap();
    assert!(changes(&tree, &long, 10_000, false).await.unwrap().patch.contains("\n 1\n"));
    let brief = changes(&tree, &long, 500, false).await.unwrap();
    assert!(!brief.cut && brief.patch.contains("+hundred") && !brief.patch.contains("\n 1\n"));
    std::fs::remove_file(tree.join("long")).unwrap();
    say(&tree, &["reset", "--quiet", "--hard", "HEAD~1"]).await;

    // Too long: whole files only.
    let short = changes(&tree, &since, found.patch.len() - 1, false).await.unwrap();
    assert!(short.cut && short.patch.starts_with("diff --git a/file") && !short.patch.contains("größe"));
    assert_eq!(changes(&tree, &since, 10, false).await.unwrap(), Changes { patch: String::new(), cut: true });
}

#[tokio::test]
async fn a_checkpoint_keeps_the_files_and_touches_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    assert!(!in_repository(root));
    repository_in(root).await;
    std::fs::create_dir_all(root.join("sub/folder")).unwrap();
    assert!(in_repository(&root.join("sub/folder")));
    std::fs::write(root.join(".gitignore"), ".env\n").unwrap();
    std::fs::write(root.join(".env"), "secret").unwrap();
    std::fs::write(root.join("file"), "staged").unwrap();
    say(root, &["add", "file"]).await;
    std::fs::write(root.join("file"), "two").unwrap();
    // A repository without a commit in the middle of the project, which Git refuses to take.
    say(&root.join("sub"), &["init", "--quiet"]).await;
    std::fs::write(root.join("new"), "new").unwrap();
    let state = async || {
        let status = say(root, &["status", "--porcelain"]).await;
        (status, say(root, &["rev-parse", "HEAD"]).await, say(root, &["ls-files", "--stage"]).await)
    };
    let before = state().await;
    checkpoint(root, "refs/crucible/a").await.unwrap();
    assert_eq!(state().await, before);
    let files = say(root, &["ls-tree", "-r", "--name-only", "refs/crucible/a"]).await;
    assert_eq!(files, ".gitignore\nfile\nnew");
    assert_eq!(say(root, &["show", "refs/crucible/a:file"]).await, "two");
    assert_eq!(say(root, &["show", "refs/crucible/a^2:file"]).await, "staged");
    assert_eq!(say(root, &["rev-parse", "refs/crucible/a^1"]).await, before.1);

    std::fs::write(root.join("file"), "three").unwrap();
    std::fs::remove_file(root.join("new")).unwrap();
    checkpoint(root, "refs/crucible/b").await.unwrap();
    std::fs::write(root.join("file"), "four").unwrap();
    let found = changes_between(root, "refs/crucible/a", "refs/crucible/b", 10_000, false).await.unwrap();
    assert!(found.patch.contains("-two") && found.patch.contains("+three") && found.patch.contains("-new"));
    assert!(!found.patch.contains("four"));
    let objects = say(root, &["count-objects"]).await;
    assert!(changes(root, "refs/crucible/b", 10_000, false).await.unwrap().patch.contains("+four"));
    assert_eq!(say(root, &["count-objects"]).await, objects);
    assert!(known(root, "refs/crucible/b").await.unwrap() && !known(root, "refs/crucible/c").await.unwrap());
}

#[tokio::test]
async fn a_change_right_after_a_commit_is_seen_later() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    repository_in(root).await;
    // Many builds of Git do not look at the fractions of a second. This makes all of them do so.
    say(root, &["config", "core.checkStat", "minimal"]).await;
    std::fs::write(root.join("file"), "six").unwrap();
    say(root, &["commit", "--quiet", "--all", "--message", "second"]).await;
    // As long as before, and in the same second, so that only the time of the index gives it away.
    std::fs::write(root.join("file"), "two").unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
    let found = changes(root, "HEAD", 10_000, false).await.unwrap();
    assert!(found.patch.contains("+two"), "{}", found.patch);
}

#[tokio::test]
async fn repositories_inside_stay_as_they_are() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    repository_in(root).await;
    std::fs::write(root.join(".gitignore"), "ignored\n").unwrap();
    assert!(inner_repositories(root, "HEAD").await.unwrap().is_empty());
    for inner in ["tools/one", "ignored"] {
        std::fs::create_dir_all(root.join(inner)).unwrap();
        repository_in(&root.join(inner)).await;
    }
    std::fs::create_dir(root.join("empty")).unwrap();
    say(&root.join("empty"), &["init", "--quiet"]).await;
    std::fs::write(root.join("empty/file"), "one").unwrap();
    checkpoint(root, "refs/crucible/a").await.unwrap();
    assert_eq!(inner_repositories(root, "HEAD").await.unwrap(), ["empty", "tools/one"]);

    for changed in ["file", "tools/one/file", "empty/file"] {
        std::fs::write(root.join(changed), "other").unwrap();
    }
    restore(root, "refs/crucible/a", "refs/crucible/b").await.unwrap();
    let read = |name: &str| std::fs::read_to_string(root.join(name)).unwrap();
    assert_eq!([read("file"), read("tools/one/file"), read("empty/file")], ["one", "other", "other"]);
}

#[tokio::test]
async fn files_go_back_to_a_checkpoint_and_forth_again() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    repository_in(root).await;
    let read = |name: &str| std::fs::read_to_string(root.join(name)).ok();
    let write = |name: &str, content: &str| std::fs::write(root.join(name), content).unwrap();
    write(".gitignore", ".env\n");
    write("file", "staged");
    say(root, &["add", "file"]).await;
    write("file", "two");
    write("gone", "still here");
    checkpoint(root, "refs/crucible/a").await.unwrap();

    write("file", "three");
    say(root, &["add", "--all"]).await;
    say(root, &["commit", "--quiet", "--message", "second"]).await;
    let head = say(root, &["rev-parse", "HEAD"]).await;
    std::fs::remove_file(root.join("gone")).unwrap();
    std::fs::create_dir(root.join("folder")).unwrap();
    write("folder/new", "new");
    write(".env", "secret");
    restore(root, "refs/crucible/a", "refs/crucible/b").await.unwrap();
    assert_eq!(read("file").as_deref(), Some("two"));
    assert_eq!(read("gone").as_deref(), Some("still here"));
    assert_eq!(read(".env").as_deref(), Some("secret"));
    assert!(!root.join("folder").exists());
    assert_eq!(say(root, &["show", ":file"]).await, "staged");
    assert_eq!(say(root, &["rev-parse", "HEAD"]).await, head);

    restore(root, "refs/crucible/b", "refs/crucible/c").await.unwrap();
    assert_eq!(read("file").as_deref(), Some("three"));
    assert_eq!(read("folder/new").as_deref(), Some("new"));
    assert_eq!(read("gone"), None);
}

#[tokio::test]
async fn only_the_chosen_files_go_back() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    repository_in(root).await;
    let read = |name: &str| std::fs::read_to_string(root.join(name)).ok();
    let write = |name: &str, content: &str| std::fs::write(root.join(name), content).unwrap();
    std::fs::create_dir(root.join("in")).unwrap();
    for name in ["other", "gone", "in/[a] b"] {
        write(name, "one");
    }
    say(root, &["add", "--all"]).await;
    say(root, &["commit", "--quiet", "--message", "more"]).await;
    for name in ["file", "other", "in/[a] b", "in/a b", "new"] {
        write(name, "two");
    }
    std::fs::remove_file(root.join("gone")).unwrap();
    say(root, &["add", "--all"]).await;

    let discard = async |folder: &Path, paths: &[&str], before: &str| {
        let paths: Vec<String> = paths.iter().map(|it| (*it).to_owned()).collect();
        super::discard(folder, "HEAD", &paths, before).await
    };
    discard(root, &["file", "in/[a] b", "gone", "new"], "refs/crucible/a").await.unwrap();
    assert_eq!((read("file").as_deref(), read("in/[a] b").as_deref()), (Some("one"), Some("one")));
    assert_eq!((read("gone").as_deref(), read("new")), (Some("one"), None));
    assert_eq!((read("other").as_deref(), read("in/a b").as_deref()), (Some("two"), Some("two")));
    assert_eq!(say(root, &["status", "--porcelain"]).await, "A  \"in/a b\"\nM  other");

    // The same way back, also from a folder inside.
    let back = ["new".to_owned()];
    super::discard(root, "refs/crucible/a", &back, "refs/crucible/b").await.unwrap();
    assert_eq!(read("new").as_deref(), Some("two"));
    discard(&root.join("in"), &["in/a b"], "refs/crucible/c").await.unwrap();
    assert_eq!((read("in/a b"), read("other").as_deref()), (None, Some("two")));

    // What has not changed, is not listed or lies elsewhere is refused, and nothing else goes back then.
    for paths in [&["other", "file"][..], &["other", "../x"], &["other", ".git/config"], &[]] {
        assert!(discard(root, paths, "refs/crucible/d").await.is_err(), "{paths:?}");
        assert_eq!(read("other").as_deref(), Some("two"));
    }
    assert!(discard(&root.join("in"), &["other"], "refs/crucible/d").await.is_err());
}

#[tokio::test]
async fn lines_that_differ_only_in_spaces_can_be_left_out() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    repository_in(root).await;
    std::fs::write(root.join("file"), "  one\ntwo\n").unwrap();
    std::fs::write(root.join("other"), "a b\n").unwrap();
    say(root, &["add", "--all"]).await;
    say(root, &["commit", "--quiet", "--message", "more"]).await;
    std::fs::write(root.join("file"), "\tone\nthree\n").unwrap();
    std::fs::write(root.join("other"), "a  b\n").unwrap();
    let all = changes(root, "HEAD", 10_000, false).await.unwrap().patch;
    assert!(all.contains("+\tone") && all.contains("b/other"));
    let found = changes(root, "HEAD", 10_000, true).await.unwrap().patch;
    assert!(found.contains("\n \tone\n-two\n+three") && !found.contains("other"), "{found}");
}

#[tokio::test]
async fn a_single_commit_has_its_own_changes() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    repository_in(root).await;
    std::fs::write(root.join("second"), "two\n").unwrap();
    say(root, &["add", "--all"]).await;
    say(root, &["commit", "--quiet", "--message", "second"]).await;
    std::fs::write(root.join("third"), "three\n").unwrap();
    let id = async |name: &str| text(&run(root, ["rev-parse", name]).await.unwrap().stdout);
    let of = async |id: &str| changes_of(root, id, None, 10_000, false).await.unwrap();
    let found = of(&id("HEAD").await).await.unwrap().patch;
    assert!(found.contains("+two") && !found.contains("three"), "{found}");
    let first = id("HEAD~1").await;
    assert!(of(&first).await.is_some_and(|it| !it.cut));
    for other in ["", "HEAD", "--output=x", &"0".repeat(40)] {
        assert_eq!(of(other).await, None, "{other}");
    }
    // From any other commit, also a later one, which turns the changes around.
    let head = id("HEAD").await;
    let since = async |from: &str, to: &str| changes_of(root, to, Some(from), 10_000, false).await.unwrap();
    let back = since(&head, &first).await.unwrap().patch;
    assert!(back.contains("-two"), "{back}");
    assert_eq!(since(&first, &head).await.unwrap().patch, found);
    for other in ["", "HEAD", "--output=x", &"0".repeat(40)] {
        assert_eq!(since(other, &head).await, None, "{other}");
    }
}

#[tokio::test]
async fn the_files_of_any_branch_tag_or_commit_can_be_read() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    repository_in(root).await;
    say(root, &["rm", "--quiet", "file"]).await;
    std::fs::create_dir(root.join("docs")).unwrap();
    std::fs::write(root.join("docs/read me.md"), "# old\n").unwrap();
    say(root, &["add", "--all"]).await;
    say(root, &["commit", "--quiet", "--message", "first"]).await;
    say(root, &["tag", "v1"]).await;
    std::fs::write(root.join("docs/read me.md"), "# new\n").unwrap();
    std::fs::write(root.join("later"), "later\n").unwrap();
    say(root, &["add", "--all"]).await;
    say(root, &["commit", "--quiet", "--message", "second"]).await;
    say(root, &["branch", "side", "v1"]).await;

    say(root, &["update-ref", "refs/remotes/origin/main", "main"]).await;
    say(root, &["symbolic-ref", "refs/remotes/origin/HEAD", "refs/remotes/origin/main"]).await;

    let names = crate::names(root).await.unwrap();
    let named =
        |kind| names.iter().filter(|it| it.kind == kind).map(|it| it.name.as_str()).collect::<Vec<_>>();
    assert_eq!(named(crate::Kind::Tag), ["v1"]);
    assert_eq!(named(crate::Kind::Remote), ["origin/main"]);
    assert!(named(crate::Kind::Branch).contains(&"side") && named(crate::Kind::Branch).contains(&"main"));

    let old = crate::resolve(root, "v1").await.unwrap().unwrap();
    assert_eq!(crate::resolve(root, "side").await.unwrap(), Some(old.clone()));
    let new = crate::resolve(root, "main").await.unwrap().unwrap();
    assert_eq!(crate::files_at(root, &old, 10).await.unwrap(), (vec!["docs/read me.md".to_owned()], false));
    assert!(crate::files_at(root, &new, 1).await.unwrap().1, "there are more");
    assert_eq!(crate::file_at(root, &old, "docs/read me.md").await.unwrap().unwrap(), b"# old\n");
    assert_eq!(crate::file_at(root, &new, "docs/read me.md").await.unwrap().unwrap(), b"# new\n");
    assert_eq!(crate::file_at(root, &old, "later").await.unwrap(), None);
    assert_eq!(crate::file_at(root, &old, "docs").await.unwrap(), None);
    // Nothing that Git would take as an option, and nothing that is not there.
    for name in ["--output=x", "", "nowhere"] {
        assert_eq!(crate::resolve(root, name).await.unwrap(), None, "{name}");
    }
}

#[tokio::test]
async fn one_section_goes_back_and_the_others_stay() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    repository_in(root).await;
    // Git for Windows would write the file back with other line ends.
    say(root, &["config", "core.autocrlf", "false"]).await;
    std::fs::create_dir(root.join("in")).unwrap();
    let file = root.join("in/a b");
    let read = || std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, "one\ntwo\n\nthree\r\nfour\nfive").unwrap();
    say(root, &["add", "--all"]).await;
    say(root, &["commit", "--quiet", "--message", "more"]).await;
    // Something new above, a line gone below an empty one, and another end.
    std::fs::write(&file, "zero\nnull\none\ntwo\n\nfour\nsix\n").unwrap();
    let lines = |it: &[&str]| it.iter().map(|it| (*it).to_owned()).collect::<Vec<_>>();
    let section = |old, new, removed: &[&str], added: &[&str]| Section {
        old,
        new,
        removed: lines(removed),
        added: lines(added),
    };
    let discard = async |folder: &Path, section: &Section, before: &str| {
        discard_section(folder, "HEAD", "in/a b", section, before).await
    };
    let gone = section(4, 6, &["three"], &[]);
    let others = [
        section(4, 5, &["three"], &[]),
        section(3, 6, &[""], &[]),
        section(4, 6, &["tree"], &[]),
        section(1, 1, &[], &["zero"]),
        section(0, 0, &[], &[]),
        section(90, 90, &["three"], &[]),
    ];
    let before = read();
    for other in &others {
        let error = discard(root, other, "refs/crucible/a").await.unwrap_err();
        assert_eq!(error.downcast_ref(), Some(&Refusal::Moved), "{other:?}");
        assert_eq!(read(), before);
    }
    discard(root, &gone, "refs/crucible/a").await.unwrap();
    assert_eq!(read(), "zero\nnull\none\ntwo\n\nthree\r\nfour\nsix\n");
    assert!(discard(root, &gone, "refs/crucible/b").await.is_err());
    discard(&root.join("in"), &section(6, 8, &["five"], &["six"]), "refs/crucible/b").await.unwrap();
    assert_eq!(read(), "zero\nnull\none\ntwo\n\nthree\r\nfour\nfive");
    discard(root, &section(1, 1, &[], &["zero", "null"]), "refs/crucible/c").await.unwrap();
    assert_eq!(say(root, &["status", "--porcelain"]).await, "");

    // All of it comes back like a whole file.
    super::discard(root, "refs/crucible/a", &["in/a b".to_owned()], "refs/crucible/d").await.unwrap();
    assert_eq!(read(), before);
}

#[tokio::test]
async fn nothing_is_restored_over_what_no_checkpoint_has() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    repository_in(root).await;
    let read = |name: &str| std::fs::read_to_string(root.join(name)).unwrap();
    std::fs::write(root.join("settings"), "old").unwrap();
    checkpoint(root, "refs/crucible/a").await.unwrap();
    std::fs::write(root.join(".gitignore"), "settings\n").unwrap();
    std::fs::write(root.join("settings"), "secret").unwrap();
    std::fs::write(root.join("file"), "two").unwrap();
    let error = restore(root, "refs/crucible/a", "refs/crucible/b").await.unwrap_err();
    assert!(error.to_string().contains("settings"), "{error}");
    assert_eq!((read("settings"), read("file")), ("secret".into(), "two".into()));
    assert!(restore(root, "refs/crucible/unknown", "refs/crucible/b").await.is_err());
    assert_eq!(read("file"), "two");

    // In the middle of a merge, there is no single state to come back to.
    std::fs::remove_file(root.join("settings")).unwrap();
    say(root, &["commit", "--quiet", "--all", "--message", "ours"]).await;
    say(root, &["checkout", "--quiet", "-b", "other", "HEAD^"]).await;
    std::fs::write(root.join("file"), "theirs").unwrap();
    say(root, &["commit", "--quiet", "--all", "--message", "theirs"]).await;
    assert!(!run(root, ["merge", "main"]).await.unwrap().status.success());
    let before = read("file");
    let error = restore(root, "refs/crucible/a", "refs/crucible/c").await.unwrap_err();
    assert!(error.to_string().contains("merge"), "{error}");
    assert_eq!(read("file"), before);
}

#[tokio::test]
async fn only_what_nothing_else_needs_counts_as_the_size_of_checkpoints() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    repository_in(root).await;
    let size = async || checkpoints_size(root, "refs/crucible/", 0).await.unwrap();
    assert_eq!(size().await, 0);
    // Nothing that Git could make much smaller.
    let mut number = 1_u64;
    let noise = std::iter::repeat_with(|| {
        number = number.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (number >> 56) as u8
    });
    let noise: Vec<u8> = noise.take(100_000).collect();
    std::fs::write(root.join("file"), noise).unwrap();
    checkpoint(root, "refs/crucible/thread/turn/start").await.unwrap();
    assert!((90_000..200_000).contains(&size().await));
    say(root, &["commit", "--quiet", "--all", "--message", "the same"]).await;
    assert!(size().await < 10_000);
}

#[tokio::test]
async fn only_the_checkpoints_that_were_meant_are_forgotten() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    repository_in(root).await;
    for name in ["refs/crucible/a", "refs/crucible/b"] {
        checkpoint(root, name).await.unwrap();
    }
    let found = checkpoints(root, "refs/crucible/").await.unwrap();
    assert_eq!(found.len(), 2);
    assert!(found.iter().all(|it| it.made > 1_700_000_000));
    let first = found.iter().find(|it| it.name == "refs/crucible/a").unwrap().clone();
    forget(root, std::slice::from_ref(&first)).await.unwrap();
    let left = checkpoints(root, "refs/crucible/").await.unwrap();
    assert_eq!(left.iter().map(|it| it.name.as_str()).collect::<Vec<_>>(), ["refs/crucible/b"]);
    // It was made anew, so what was found before says nothing about it.
    let other = Checkpoint { commit: say(root, &["rev-parse", "HEAD"]).await, ..left[0].clone() };
    assert!(forget(root, &[other]).await.is_err());
    assert!(known(root, "refs/crucible/b").await.unwrap());
    assert_eq!(say(root, &["branch", "--list"]).await, "* main");
}

#[tokio::test]
async fn the_history_lists_the_newest_commit_first_with_its_branches_and_tags() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    say(root, &["init", "--quiet", "--initial-branch=main"]).await;
    say(root, &["config", "user.name", "Test"]).await;
    say(root, &["config", "user.email", "test@example.invalid"]).await;
    assert_eq!(crate::history(root, 10, None).await.unwrap(), []);
    for title in ["First", "Second", "Third"] {
        say(root, &["commit", "--quiet", "--allow-empty", "--message", title]).await;
    }
    say(root, &["tag", "v1"]).await;
    let all = crate::history(root, 10, None).await.unwrap();
    let titles: Vec<_> = all.iter().map(|it| it.title.as_str()).collect();
    assert_eq!(titles, ["Third", "Second", "First"]);
    assert_eq!(all[0].refs, ["main", "v1"]);
    assert_eq!((all[1].refs.len(), all[0].author.as_str(), all[0].id.len()), (0, "Test", 40));
    assert!(all[0].at >= all[2].at && all[0].at > 1_600_000_000);
    assert_eq!((all[0].parents.as_slice(), all[2].parents.len()), (std::slice::from_ref(&all[1].id), 0));
    assert_eq!(crate::history(root, 2, None).await.unwrap().len(), 2);
}

#[tokio::test]
async fn a_step_of_the_branch_is_undone_and_the_undoing_too() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    say(root, &["init", "--quiet", "--initial-branch=main"]).await;
    say(root, &["config", "user.name", "Test"]).await;
    say(root, &["config", "user.email", "test@example.invalid"]).await;
    assert_eq!(crate::steps(root, 10).await.unwrap(), []);
    for title in ["First", "Second", "Third"] {
        say(root, &["commit", "--quiet", "--allow-empty", "--message", title]).await;
    }
    let titles = |all: Vec<crate::Logged>| all.into_iter().map(|it| it.title).collect::<Vec<_>>();
    let steps = crate::steps(root, 10).await.unwrap();
    let said: Vec<_> = steps.iter().map(|it| it.what.as_str()).collect();
    // The first commit has nothing before it.
    assert_eq!(said, ["commit: Third", "commit: Second"]);
    std::fs::write(root.join("note.txt"), "kept").unwrap();
    crate::go_back(root, &steps[1].before).await.unwrap();
    assert_eq!(titles(crate::history(root, 10, None).await.unwrap()), ["First"]);
    assert_eq!(std::fs::read_to_string(root.join("note.txt")).unwrap(), "kept");
    let again = crate::steps(root, 10).await.unwrap();
    assert!(again[0].what.starts_with("reset: moving to"), "{:?}", again[0]);
    crate::go_back(root, &again[0].before).await.unwrap();
    assert_eq!(titles(crate::history(root, 10, None).await.unwrap()), ["Third", "Second", "First"]);
    assert!(crate::go_back(root, "HEAD~1").await.is_err());
}

/// Gives the newest commit a signature that nobody can check, and has Git say so in every log.
async fn sign(root: &Path) {
    let commit = say(root, &["cat-file", "commit", "HEAD"]).await;
    let (head, message) = commit.split_once("\n\n").unwrap();
    let signature = "gpgsig -----BEGIN PGP SIGNATURE-----\n \n AAAA\n -----END PGP SIGNATURE-----";
    std::fs::write(root.join(".git/signed"), format!("{head}\n{signature}\n\n{message}\n")).unwrap();
    let signed = say(root, &["hash-object", "-t", "commit", "-w", ".git/signed"]).await;
    say(root, &["reset", "--quiet", "--soft", &signed]).await;
    say(root, &["config", "log.showSignature", "true"]).await;
    // What a program says about it comes in between, and this one says that it knows no such option.
    say(root, &["config", "gpg.program", "git"]).await;
}

#[tokio::test]
async fn commits_are_read_the_same_if_git_shows_their_signatures() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    repository_in(root).await;
    let first = say(root, &["rev-parse", "HEAD"]).await;
    say(root, &["commit", "--quiet", "--allow-empty", "--message", "second"]).await;
    sign(root).await;
    let head = say(root, &["rev-parse", "HEAD"]).await;
    // It would be in front of what was asked for.
    assert!(!say(root, &["log", "-1", "--format=%H"]).await.starts_with(&head));

    assert_eq!(crate::history(root, 1, None).await.unwrap()[0].id, head);
    let base = Base { name: None, commit: first };
    assert_eq!(beyond_base(root, &base, 10).await.unwrap().commits[0].id, head);
    let ids: Vec<_> = outgoing(root).await.unwrap().commits.into_iter().map(|it| it.id).collect();
    assert_eq!(ids.first(), Some(&head));
    say(root, &["commit", "--quiet", "--allow-empty", "--message", "third"]).await;
    assert_eq!(crate::steps(root, 10).await.unwrap()[0].before, head);
}

#[tokio::test]
async fn blame_names_the_commit_of_each_line() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    say(root, &["init", "--quiet", "--initial-branch=main"]).await;
    say(root, &["config", "user.name", "Test"]).await;
    say(root, &["config", "user.email", "test@example.invalid"]).await;
    std::fs::write(root.join("a.txt"), "one\ntwo\n").unwrap();
    say(root, &["add", "."]).await;
    say(root, &["commit", "--quiet", "--message", "First"]).await;
    std::fs::write(root.join("a.txt"), "one\nTWO\nthree\n").unwrap();
    say(root, &["commit", "--quiet", "--all", "--message", "Second"]).await;
    let (found, cut) = crate::blame(root, "a.txt", 100).await.unwrap();
    assert!(!cut);
    let seen: Vec<_> = found.iter().map(|it| (it.title.as_str(), it.first, it.lines.clone())).collect();
    assert_eq!(
        seen,
        [("First", 1, vec!["one".to_owned()]), ("Second", 2, vec!["TWO".to_owned(), "three".to_owned()])]
    );
    assert_eq!(found[0].author, "Test");
    assert!(crate::blame(root, "missing.txt", 100).await.is_err());
}

#[tokio::test]
async fn the_history_of_a_file_follows_it_when_it_is_moved() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    say(root, &["init", "--quiet", "--initial-branch=main"]).await;
    say(root, &["config", "user.name", "Test"]).await;
    say(root, &["config", "user.email", "test@example.invalid"]).await;
    std::fs::write(root.join("notes.txt"), "one\ntwo\nthree\n").unwrap();
    std::fs::write(root.join("other.txt"), "else\n").unwrap();
    say(root, &["add", "."]).await;
    say(root, &["commit", "--quiet", "--message", "Write notes"]).await;
    std::fs::write(root.join("other.txt"), "more\n").unwrap();
    say(root, &["commit", "--quiet", "--all", "--message", "Change the other"]).await;
    say(root, &["mv", "notes.txt", "kept.txt"]).await;
    say(root, &["commit", "--quiet", "--message", "Move notes"]).await;
    let of = |file| async move {
        let found = crate::history(root, 10, Some(file)).await.unwrap();
        found.into_iter().map(|it| it.title).collect::<Vec<_>>()
    };
    assert_eq!(of("kept.txt").await, ["Move notes", "Write notes"]);
    assert_eq!(of("other.txt").await, ["Change the other", "Write notes"]);
}

#[test]
fn a_refused_push_says_why() {
    use crate::Refusal::*;
    let cases = [
        (" ! [rejected]        work -> work (fetch first)\nerror: failed to push some refs", Some(Behind)),
        (" ! [rejected]        work -> work (non-fast-forward)", Some(Behind)),
        ("remote: error: GH006: Protected branch update failed for refs/heads/main.", Some(Protected)),
        ("remote: error: GH013: Repository rule violations found for refs/heads/main.", Some(Protected)),
        (
            "remote: error: GH001: Large files detected. You may want to try Git Large File Storage",
            Some(LargeFile),
        ),
        ("remote: error: GH007: Your push would publish a private email address.", Some(PrivateEmail)),
        ("remote: Permission to someone/thing.git denied to other.", Some(NoPermission)),
        (
            "fatal: unable to access 'https://example.invalid/': The requested URL returned error: 403",
            Some(NoPermission),
        ),
        ("git@example.invalid: Permission denied (publickey).", Some(NoSignIn)),
        ("fatal: Authentication failed for 'https://example.invalid/'", Some(NoSignIn)),
        (
            "fatal: could not read Username for 'https://example.invalid': terminal prompts disabled",
            Some(NoSignIn),
        ),
        ("fatal: the remote end hung up unexpectedly", None),
    ];
    for (said, why) in cases {
        assert_eq!(
            crate::outgoing::rejected(said).map(|it| it.to_string()),
            why.map(|it| it.to_string()),
            "{said}"
        );
    }
}

#[tokio::test]
async fn work_is_committed_and_pushed_in_the_users_name_only() {
    let dir = tempfile::tempdir().unwrap();
    let (server, root, tree) =
        (dir.path().join("server"), dir.path().join("project"), dir.path().join("tree"));
    std::fs::create_dir(&server).unwrap();
    std::fs::create_dir(&root).unwrap();
    say(&server, &["init", "--quiet", "--bare"]).await;
    repository_in(&root).await;
    add_worktree(&root, &tree, "work", None).await.unwrap();
    assert_eq!(outgoing(&tree).await.unwrap().remote, None);
    assert!(push(&tree, &nobody).await.unwrap_err().to_string().contains("no server"));

    say(&root, &["remote", "add", "origin", &server.to_string_lossy()]).await;
    say(&root, &["push", "--quiet", "origin", "main"]).await;
    std::fs::write(tree.join("new"), "").unwrap();
    let found = outgoing(&tree).await.unwrap();
    assert_eq!((found.uncommitted, found.commits.len()), (true, 0));
    assert!(commit_all(&tree, " ", &nobody).await.is_err());
    commit_all(&tree, "Add a file\n\nFor a reason", &nobody).await.unwrap();
    let found = outgoing(&tree).await.unwrap();
    assert_eq!((found.uncommitted, found.remote.as_deref()), (false, Some("origin")));
    assert_eq!(found.commits.iter().map(|it| it.title.as_str()).collect::<Vec<_>>(), ["Add a file"]);
    assert_eq!(say(&tree, &["log", "-1", "--format=%an"]).await, "Test");
    push(&tree, &nobody).await.unwrap();
    assert_eq!(outgoing(&tree).await.unwrap().commits, []);
    // Large files are named before they are committed, the largest first, and small ones are not.
    let sized =
        |name: &str, bytes: u64| std::fs::File::create(tree.join(name)).unwrap().set_len(bytes).unwrap();
    sized("small", 1_000);
    sized("warned", crate::outgoing::LARGE);
    std::fs::create_dir(tree.join("inner")).unwrap();
    sized("inner/refused", 2 * crate::outgoing::LARGE + 1);
    let large = outgoing(&tree).await.unwrap().large;
    let names: Vec<_> = large.iter().map(|it| it.0.as_str()).collect();
    assert_eq!(names, ["inner/refused", "warned"]);
    for name in ["small", "warned", "inner/refused"] {
        std::fs::remove_file(tree.join(name)).unwrap();
    }
    assert_eq!(outgoing(&tree).await.unwrap().large, []);
    // Once committed, it still goes with the push, even when the next commit removes it.
    sized("warned", crate::outgoing::LARGE);
    commit_all(&tree, "Add a large file", &nobody).await.unwrap();
    std::fs::remove_file(tree.join("warned")).unwrap();
    commit_all(&tree, "Remove it again", &nobody).await.unwrap();
    let found = outgoing(&tree).await.unwrap();
    assert_eq!(found.large, []);
    assert_eq!(found.pushed_large, [("warned".to_owned(), crate::outgoing::LARGE)]);
    say(&tree, &["reset", "--quiet", "--hard", "HEAD~2"]).await;
    assert_eq!(outgoing(&tree).await.unwrap().pushed_large, []);
    // It is on the server now, but not in the branch it is meant for.
    let titles = |found: Option<(String, Vec<Commit>)>| {
        found.map(|(onto, all)| (onto, all.into_iter().map(|it| it.title).collect::<Vec<_>>()))
    };
    let waits = Some(("main".to_owned(), vec!["Add a file".to_owned()]));
    assert_eq!(titles(leaving(&tree, None).await.unwrap().unwrap().beyond), waits);
    assert_eq!(titles(leaving(&tree, Some("gone")).await.unwrap().unwrap().beyond), waits);
    assert_eq!(leaving(&root, None).await.unwrap().unwrap().beyond, None, "it is that branch");
    say(&root, &["push", "--quiet", "origin", "main:next"]).await;
    let next = titles(leaving(&tree, Some("next")).await.unwrap().unwrap().beyond);
    assert_eq!(next.map(|it| it.0).as_deref(), Some("next"));

    // An agent that commits by itself may sign.
    let signed = "More\n\nCo-Authored-By: Claude <noreply@example.invalid>";
    assert!(commit_all(&tree, signed, &nobody).await.is_err());
    say(&tree, &["commit", "--quiet", "--allow-empty", "--message", signed]).await;
    assert!(outgoing(&tree).await.unwrap().commits[0].credits_agent);
    assert!(push(&tree, &nobody).await.unwrap_err().to_string().contains("More"));
    say(&tree, &["commit", "--quiet", "--amend", "--allow-empty", "--message", "Explain Claude Code"]).await;
    push(&tree, &nobody).await.unwrap();
    let there = say(&server, &["log", "--format=%s", "work"]).await;
    assert_eq!(there, "Explain Claude Code\nAdd a file\nfirst");
}

#[tokio::test]
async fn nothing_on_the_server_is_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let (server, root) = (dir.path().join("server"), dir.path().join("project"));
    std::fs::create_dir(&server).unwrap();
    std::fs::create_dir(&root).unwrap();
    say(&server, &["init", "--quiet", "--bare"]).await;
    repository_in(&root).await;
    say(&root, &["remote", "add", "origin", &server.to_string_lossy()]).await;
    push(&root, &nobody).await.unwrap();
    let pushed = say(&server, &["rev-parse", "main"]).await;
    say(&root, &["commit", "--quiet", "--amend", "--message", "other"]).await;
    assert!(push(&root, &nobody).await.is_err());
    assert_eq!(say(&server, &["rev-parse", "main"]).await, pushed);
}

#[tokio::test]
async fn a_commit_takes_nothing_from_beside_the_folder() {
    let dir = tempfile::tempdir().unwrap();
    let (root, part) = (dir.path(), dir.path().join("part"));
    std::fs::create_dir(&part).unwrap();
    repository_in(root).await;
    std::fs::write(root.join("beside"), "").unwrap();
    assert!(!outgoing(&part).await.unwrap().uncommitted);
    std::fs::write(part.join("new"), "").unwrap();
    assert!(outgoing(&part).await.unwrap().uncommitted);
    commit_all(&part, "Add a file", &nobody).await.unwrap();
    assert!(!outgoing(&part).await.unwrap().uncommitted);
    assert_eq!(say(root, &["status", "--porcelain"]).await, "?? beside");
}

#[tokio::test]
async fn a_worktree_starts_at_the_chosen_branch() {
    let dir = tempfile::tempdir().unwrap();
    let (root, server) = (dir.path().join("project"), dir.path().join("server"));
    for folder in [&root, &server] {
        std::fs::create_dir(folder).unwrap();
    }
    repository_in(&root).await;
    say(&server, &["init", "--quiet", "--bare", "--initial-branch", "main"]).await;
    say(&root, &["remote", "add", "origin", &server.to_string_lossy()]).await;
    say(&root, &["checkout", "--quiet", "-b", "next"]).await;
    std::fs::write(root.join("file"), "next").unwrap();
    say(&root, &["commit", "--quiet", "--all", "--message", "next"]).await;
    say(&root, &["push", "--quiet", "origin", "next:later"]).await;
    say(&root, &["remote", "set-head", "origin", "later"]).await;
    assert_eq!(repository(&root).await.unwrap().unwrap().usual.as_deref(), Some("later"));
    say(&root, &["checkout", "--quiet", "main"]).await;
    let mut branches = repository(&root).await.unwrap().unwrap().branches;
    branches.sort();
    assert_eq!(branches, ["main", "next", "origin/later"]);

    for (index, from) in ["next", "origin/later"].into_iter().enumerate() {
        let (tree, branch) = (dir.path().join(format!("tree{index}")), format!("work{index}"));
        add_worktree(&root, &tree, &branch, Some(from)).await.unwrap();
        assert_eq!(std::fs::read_to_string(tree.join("file")).unwrap(), "next");
        let since = base(&tree, Some(&root), Some(from), None).await.unwrap().commit;
        assert_eq!(changes(&tree, &since, 10_000, false).await.unwrap(), Changes::default());
        // Compared with what the project is on, everything of the other branch would be the thread's.
        let since = base(&tree, Some(&root), Some("gone"), None).await.unwrap().commit;
        assert!(changes(&tree, &since, 10_000, false).await.unwrap().patch.contains("+next"));
    }
    for base in ["gone", "--force", "HEAD"] {
        let tree = dir.path().join("none");
        assert!(add_worktree(&root, &tree, "none", Some(base)).await.is_err(), "{base}");
        assert!(!tree.exists());
    }
}

#[tokio::test]
async fn the_server_is_asked_for_the_branch_that_is_followed_there() {
    let dir = tempfile::tempdir().unwrap();
    let [root, server, other] = ["project", "server", "other"].map(|it| dir.path().join(it));
    std::fs::create_dir(&root).unwrap();
    repository_in(&root).await;
    let at = |it: &Path| it.to_string_lossy().into_owned();
    assert_eq!(server_tip(&root, None).await.unwrap(), None);
    for (from, to, bare) in [(&root, &server, true), (&server, &other, false)] {
        let kind = if bare { "--bare" } else { "--no-local" };
        say(dir.path(), &["clone", "--quiet", kind, &at(from), &at(to)]).await;
    }
    say(&root, &["remote", "add", "origin", &at(&server)]).await;
    for (name, value) in [("user.name", "Test"), ("user.email", "test@example.invalid")] {
        say(&other, &["config", name, value]).await;
    }
    let step = async |branch: &str| {
        say(&other, &["checkout", "--quiet", "-B", branch]).await;
        say(&other, &["commit", "--quiet", "--allow-empty", "--message", branch]).await;
        say(&other, &["push", "--quiet", "origin", branch]).await;
        say(&other, &["rev-parse", "HEAD"]).await
    };
    // It follows none, so the one with its name counts.
    let main = step("main").await;
    assert_eq!(server_tip(&root, None).await.unwrap(), Some(main.clone()));
    let next = step("next").await;
    say(&root, &["fetch", "--quiet"]).await;
    say(&root, &["branch", "--quiet", "--track", "mine", "origin/next"]).await;
    assert_eq!(server_tip(&root, Some("mine")).await.unwrap(), Some(next));
    // Where the server does not answer, what is known has to do.
    std::fs::rename(&server, dir.path().join("away")).unwrap();
    assert_eq!(server_tip(&root, Some("main")).await.unwrap(), Some(main));
    for none in ["gone", "--all"] {
        assert_eq!(server_tip(&root, Some(none)).await.unwrap(), None);
    }
}

#[tokio::test]
async fn what_is_in_repositories_inside_a_worktree_is_not_lost_either() {
    let dir = tempfile::tempdir().unwrap();
    let [root, part, tree] = ["project", "part", "tree"].map(|it| dir.path().join(it));
    for folder in [&root, &part] {
        std::fs::create_dir(folder).unwrap();
        repository_in(folder).await;
    }
    std::fs::write(part.join(".gitignore"), ".env\n").unwrap();
    say(&part, &["add", "."]).await;
    say(&part, &["commit", "--quiet", "--message", "ignore"]).await;
    let file = ["-c", "protocol.file.allow=always", "submodule"];
    let part = part.to_string_lossy().into_owned();
    say(&root, &[&file[..], &["--quiet", "add", &part, "lib"]].concat()).await;
    say(&root, &["commit", "--quiet", "--all", "--message", "part"]).await;
    add_worktree(&root, &tree, "work", None).await.unwrap();
    assert!(adds_nothing(&root, &tree, None).await.unwrap());
    say(&tree, &[&file[..], &["--quiet", "update", "--init"]].concat()).await;
    assert_eq!(unsaved(&tree).await.unwrap(), [""; 0]);

    let lib = tree.join("lib");
    std::fs::write(lib.join(".env"), "secret").unwrap();
    assert_eq!(unsaved(&tree).await.unwrap(), ["lib/.env"]);
    assert_eq!(remove_worktree(&root, &tree, false).await.unwrap(), ["lib/.env"]);
    assert!(unsaved_but(&tree, Keeping::Changes).await.unwrap().is_empty());
    for (name, value) in [("user.name", "Test"), ("user.email", "test@example.invalid")] {
        say(&lib, &["config", name, value]).await;
    }
    say(&lib, &["commit", "--quiet", "--allow-empty", "--message", "only here"]).await;
    say(&tree, &["add", "lib"]).await;
    say(&tree, &["commit", "--quiet", "--message", "newer"]).await;
    assert!(!adds_nothing(&root, &tree, None).await.unwrap());
    let lost = unsaved_but(&tree, Keeping::Tracked).await.unwrap();
    assert!(lost.len() == 1 && lost[0].starts_with("commit ") && lost[0].ends_with(" in lib"), "{lost:?}");
    remove_worktree(&root, &tree, true).await.unwrap();
    assert!(!tree.exists());
}

#[tokio::test]
async fn only_the_usual_branch_goes_forward_and_only_if_nothing_is_in_the_way() {
    let dir = tempfile::tempdir().unwrap();
    let [root, server, other] = ["project", "server", "other"].map(|it| dir.path().join(it));
    for folder in [&root, &server] {
        std::fs::create_dir(folder).unwrap();
    }
    repository_in(&root).await;
    say(&server, &["init", "--quiet", "--bare", "--initial-branch", "main"]).await;
    say(&root, &["remote", "add", "origin", &server.to_string_lossy()]).await;
    assert!(!forward(&root).await.unwrap());
    sync(&root).await.unwrap();
    say(dir.path(), &["clone", "--quiet", &server.to_string_lossy(), &other.to_string_lossy()]).await;
    for (name, value) in [("user.name", "Test"), ("user.email", "test@example.invalid")] {
        say(&other, &["config", name, value]).await;
    }
    let news = async |text: &str| {
        std::fs::write(other.join("file"), text).unwrap();
        say(&other, &["commit", "--quiet", "--all", "--message", text]).await;
        say(&other, &["push", "--quiet"]).await;
        fetch(&root).await.unwrap();
    };
    let now = || std::fs::read_to_string(root.join("file")).unwrap();
    news("two").await;
    std::fs::write(root.join("mine"), "").unwrap();
    assert!(!forward(&root).await.unwrap() && now() == "one");
    std::fs::remove_file(root.join("mine")).unwrap();
    assert!(forward(&root).await.unwrap() && now() == "two");
    assert!(!forward(&root).await.unwrap());

    // Another branch waits for the user.
    say(&root, &["switch", "--quiet", "--create", "work", "--track", "origin/main"]).await;
    news("three").await;
    assert!(!forward(&root).await.unwrap() && now() == "two");
    say(&root, &["switch", "--quiet", "main"]).await;
    say(&root, &["commit", "--quiet", "--allow-empty", "--message", "mine"]).await;
    assert!(!forward(&root).await.unwrap() && now() == "two");
}

#[tokio::test]
async fn a_branch_is_synced_only_forward() {
    let dir = tempfile::tempdir().unwrap();
    let [root, server, other] = ["project", "server", "other"].map(|it| dir.path().join(it));
    for folder in [&root, &server] {
        std::fs::create_dir(folder).unwrap();
    }
    repository_in(&root).await;
    say(&server, &["init", "--quiet", "--bare", "--initial-branch", "main"]).await;
    say(&root, &["remote", "add", "origin", &server.to_string_lossy()]).await;
    let at = |tracking: Option<Tracking>| tracking.map(|it| (it.upstream, it.ahead, it.behind));
    assert_eq!(at(tracking(&root).await.unwrap()), Some((None, 0, 0)));

    // Not on the server yet: it is put there.
    assert_eq!(at(sync(&root).await.unwrap()), Some((Some("origin/main".into()), 0, 0)));
    say(dir.path(), &["clone", "--quiet", &server.to_string_lossy(), &other.to_string_lossy()]).await;
    for (name, value) in [("user.name", "Test"), ("user.email", "test@example.invalid")] {
        say(&other, &["config", name, value]).await;
    }
    std::fs::write(other.join("file"), "two").unwrap();
    say(&other, &["commit", "--quiet", "--all", "--message", "two"]).await;
    say(&other, &["push", "--quiet"]).await;

    // Fetching only tells what is new, and syncing takes it.
    fetch(&root).await.unwrap();
    assert_eq!(at(tracking(&root).await.unwrap()), Some((Some("origin/main".into()), 0, 1)));
    assert_eq!(std::fs::read_to_string(root.join("file")).unwrap(), "one");
    assert_eq!(at(sync(&root).await.unwrap()), Some((Some("origin/main".into()), 0, 0)));
    assert_eq!(std::fs::read_to_string(root.join("file")).unwrap(), "two");

    // What is new here goes there.
    std::fs::write(root.join("file"), "three").unwrap();
    say(&root, &["commit", "--quiet", "--all", "--message", "three"]).await;
    assert_eq!(at(sync(&root).await.unwrap()), Some((Some("origin/main".into()), 0, 0)));

    // Apart, nothing moves.
    say(&other, &["pull", "--quiet"]).await;
    std::fs::write(other.join("other"), "there").unwrap();
    say(&other, &["add", "other"]).await;
    say(&other, &["commit", "--quiet", "--message", "there"]).await;
    say(&other, &["push", "--quiet"]).await;
    std::fs::write(root.join("file"), "here").unwrap();
    say(&root, &["commit", "--quiet", "--all", "--message", "here"]).await;
    let refused = sync(&root).await.unwrap_err();
    assert!(matches!(refused.downcast_ref(), Some(Refusal::Diverged)), "{refused:#}");
    assert_eq!(at(tracking(&root).await.unwrap()), Some((Some("origin/main".into()), 1, 1)));
    assert!(!root.join("other").exists());
}

#[tokio::test]
async fn work_is_compared_to_the_branch_that_is_meant() {
    let dir = tempfile::tempdir().unwrap();
    let [root, server, tree] = ["project", "server", "tree"].map(|it| dir.path().join(it));
    for folder in [&root, &server] {
        std::fs::create_dir(folder).unwrap();
    }
    repository_in(&root).await;
    let new =
        ["-c", "user.name=T", "-c", "user.email=t@example.invalid", "commit", "--quiet", "--allow-empty"];
    let commit = async |folder: &Path, title: &str| {
        say(folder, &[&new[..], &["--message", title]].concat()).await;
    };
    let titles = async |base: &Base, most| {
        let found = beyond_base(&root, base, most).await.unwrap();
        (found.commits.into_iter().map(|it| it.title).collect::<Vec<_>>(), found.more)
    };
    // Without a server only what is not committed counts.
    let alone = base(&root, None, None, None).await.unwrap();
    assert_eq!(alone, Base { name: None, commit: "HEAD".into() });
    assert_eq!(titles(&alone, 9).await, (Vec::new(), false));

    say(&server, &["init", "--quiet", "--bare", "--initial-branch", "main"]).await;
    say(&root, &["remote", "add", "origin", &server.to_string_lossy()]).await;
    say(&root, &["push", "--quiet", "--set-upstream", "origin", "main"]).await;
    commit(&root, "two").await;
    commit(&root, "three").await;
    let usual = base(&root, None, None, None).await.unwrap();
    assert_eq!(usual.name.as_deref(), Some("origin/main"));
    assert_eq!(titles(&usual, 9).await, (vec!["three".to_owned(), "two".to_owned()], false));
    assert_eq!(titles(&usual, 1).await, (vec!["three".to_owned()], true));

    // A worktree has the branch it began at, or what the project's folder is on, or the one that is chosen.
    say(&root, &["branch", "old", "origin/main"]).await;
    let path = tree.to_string_lossy().into_owned();
    say(&root, &["worktree", "add", "--quiet", "-b", "work", &path]).await;
    let named = async |start, against| base(&tree, Some(&root), start, against).await.map(|it| it.name);
    assert_eq!(named(None, None).await.unwrap().as_deref(), Some("main"));
    assert_eq!(named(Some("old"), None).await.unwrap().as_deref(), Some("old"));
    assert_eq!(named(Some("gone"), None).await.unwrap().as_deref(), Some("main"));
    assert_eq!(named(None, Some("origin/main")).await.unwrap().as_deref(), Some("origin/main"));
    assert!(named(None, Some("gone")).await.is_err());
}

#[tokio::test]
async fn a_branch_only_takes_what_its_server_has() {
    let dir = tempfile::tempdir().unwrap();
    let [root, server, other] = ["project", "server", "other"].map(|it| dir.path().join(it));
    for folder in [&root, &server] {
        std::fs::create_dir(folder).unwrap();
    }
    repository_in(&root).await;
    say(&server, &["init", "--quiet", "--bare", "--initial-branch", "main"]).await;
    let address = server.to_string_lossy().into_owned();
    assert_eq!(add_remote(&root, "origin", &address).await.unwrap(), "origin");
    assert_eq!(add_remote(&root, "other", &address).await.unwrap(), "origin", "it is known already");
    assert_eq!(add_remote(&root, "origin", "elsewhere").await.unwrap(), "origin-1");
    assert!(add_remote(&root, "origin", "--upload-pack=x").await.is_err());
    push_first(&root, "origin", "main", &nobody).await.unwrap();

    say(dir.path(), &["clone", "--quiet", &address, &other.to_string_lossy()]).await;
    let new =
        ["-c", "user.name=T", "-c", "user.email=t@example.invalid", "commit", "--quiet", "--allow-empty"];
    say(&other, &[&new[..], &["--message", "two"]].concat()).await;
    say(&other, &["push", "--quiet"]).await;
    let stands = async || outgoing(&root).await.map(|it| (it.upstream, it.commits.len(), it.behind)).unwrap();
    assert_eq!(stands().await, (Some("origin/main".into()), 0, 0), "nobody asked the server yet");
    fetch(&root).await.unwrap();
    assert_eq!(stands().await, (Some("origin/main".into()), 0, 1));
    assert_eq!(catch_up(&root).await.unwrap(), 1);
    assert_eq!(catch_up(&root).await.unwrap(), 0);
    // What is only here stays here.
    say(&root, &[&new[..], &["--message", "three"]].concat()).await;
    assert_eq!(catch_up(&root).await.unwrap(), 0);
    assert_eq!(stands().await, (Some("origin/main".into()), 1, 0));
}

#[tokio::test]
async fn a_commit_that_is_missing_comes_from_the_server() {
    let dir = tempfile::tempdir().unwrap();
    let [root, server, other] = ["project", "server", "other"].map(|it| dir.path().join(it));
    for folder in [&root, &server, &other] {
        std::fs::create_dir(folder).unwrap();
    }
    repository_in(&root).await;
    repository_in(&other).await;
    say(&server, &["init", "--quiet", "--bare", "--initial-branch", "main"]).await;
    for folder in [&root, &other] {
        say(folder, &["remote", "add", "origin", &server.to_string_lossy()]).await;
    }
    std::fs::write(other.join("file"), "theirs").unwrap();
    say(&other, &["commit", "--quiet", "--all", "--message", "theirs"]).await;
    say(&other, &["push", "--quiet", "origin", "HEAD:refs/pull/7/merge"]).await;
    let theirs = say(&other, &["rev-parse", "HEAD"]).await;

    let before = say(&root, &["for-each-ref"]).await;
    assert!(bring(&root, &theirs, &["refs/pull/8/merge"]).await.is_err());
    bring(&root, &theirs, &["refs/pull/8/merge", "refs/pull/7/merge"]).await.unwrap();
    assert!(changes_between(&root, "HEAD", &theirs, 10_000, false).await.unwrap().patch.contains("+theirs"));
    assert_eq!(say(&root, &["for-each-ref"]).await, before);
    // It is here now, so nobody is asked.
    bring(&root, &theirs, &[]).await.unwrap();
    assert!(bring(&root, "--all", &["main"]).await.is_err());
}

#[tokio::test]
async fn the_branch_of_a_pull_request_is_brought_here() {
    let folder = tempfile::tempdir().unwrap();
    let [root, server, other] = ["root", "server", "other"].map(|it| folder.path().join(it));
    for folder in [&root, &server, &other] {
        std::fs::create_dir(folder).unwrap();
    }
    repository_in(&root).await;
    repository_in(&other).await;
    say(&server, &["init", "--quiet", "--bare", "--initial-branch", "main"]).await;
    for folder in [&root, &other] {
        say(folder, &["remote", "add", "origin", &server.to_string_lossy()]).await;
    }
    let push = async |words: &str, to: &str| {
        std::fs::write(other.join("file"), words).unwrap();
        say(&other, &["commit", "--quiet", "--all", "--message", words]).await;
        say(&other, &["push", "--quiet", "--force", "origin", to]).await;
        say(&other, &["rev-parse", "HEAD"]).await
    };
    let at = async |name: &str| say(&root, &["rev-parse", name]).await;
    let first = push("begun", "HEAD:refs/heads/fix/it").await;
    take_branch(&root, "refs/heads/fix/it", "fix/it").await.unwrap();
    assert_eq!(at("refs/heads/fix/it").await, first);
    assert_eq!(at("fix/it@{upstream}").await, first);
    // It goes on with the server, but not over what was added here.
    let second = push("two", "HEAD:refs/heads/fix/it").await;
    take_branch(&root, "refs/heads/fix/it", "fix/it").await.unwrap();
    assert_eq!(at("refs/heads/fix/it").await, second);
    switch(&root, "fix/it", false).await.unwrap();
    std::fs::write(root.join("file"), "mine").unwrap();
    say(&root, &["commit", "--quiet", "--all", "--message", "mine"]).await;
    let mine = at("HEAD").await;
    push("three", "HEAD:refs/heads/fix/it").await;
    take_branch(&root, "refs/heads/fix/it", "fix/it").await.unwrap();
    assert_eq!((at("HEAD").await, at("refs/heads/fix/it").await), (mine.clone(), mine));
    // One of another repository gets a name of its own.
    let foreign = push("four", "HEAD:refs/pull/7/head").await;
    take_branch(&root, "refs/pull/7/head", "pull/7").await.unwrap();
    assert_eq!(at("refs/heads/pull/7").await, foreign);
    assert!(take_branch(&root, "refs/heads/none", "none").await.is_err());
    assert!(take_branch(&root, "refs/heads/fix/it", "--all").await.is_err());
}

#[tokio::test]
async fn another_branch_is_checked_out() {
    let dir = tempfile::tempdir().unwrap();
    let [root, server] = ["project", "server"].map(|it| dir.path().join(it));
    for folder in [&root, &server] {
        std::fs::create_dir(folder).unwrap();
    }
    repository_in(&root).await;
    say(&server, &["init", "--quiet", "--bare", "--initial-branch", "main"]).await;
    say(&root, &["remote", "add", "origin", &server.to_string_lossy()]).await;
    let on = async || repository(&root).await.unwrap().unwrap().branch;

    // A new one starts where one is, and what is not committed comes along.
    std::fs::write(root.join("file"), "changed").unwrap();
    switch(&root, "feat/new", true).await.unwrap();
    assert_eq!(on().await.as_deref(), Some("feat/new"));
    assert_eq!(std::fs::read_to_string(root.join("file")).unwrap(), "changed");
    assert!(switch(&root, "feat/new", true).await.is_err(), "it is there already");
    say(&root, &["commit", "--quiet", "--all", "--message", "changed"]).await;
    say(&root, &["push", "--quiet", "origin", "feat/new"]).await;
    switch(&root, "main", false).await.unwrap();
    assert_eq!(on().await.as_deref(), Some("main"));

    // One of a server is followed from a branch of the same name, which may be there already.
    switch(&root, "origin/feat/new", false).await.unwrap();
    assert_eq!(on().await.as_deref(), Some("feat/new"));
    switch(&root, "main", false).await.unwrap();
    say(&root, &["branch", "--quiet", "-D", "feat/new"]).await;
    switch(&root, "origin/feat/new", false).await.unwrap();
    let followed = tracking(&root).await.unwrap().unwrap();
    assert_eq!(
        (followed.branch.as_str(), followed.upstream.as_deref()),
        ("feat/new", Some("origin/feat/new"))
    );

    // Nothing that was changed here is lost.
    std::fs::write(root.join("file"), "not saved").unwrap();
    for branch in ["main", "gone", "--discard-changes", "HEAD"] {
        assert!(switch(&root, branch, false).await.is_err(), "{branch}");
        assert_eq!(std::fs::read_to_string(root.join("file")).unwrap(), "not saved");
    }
    assert_eq!(on().await.as_deref(), Some("feat/new"));
}

#[tokio::test]
async fn a_worktree_that_was_interrupted_is_made_again() {
    let dir = tempfile::tempdir().unwrap();
    let (root, tree) = (dir.path().join("project"), dir.path().join("tree"));
    std::fs::create_dir(&root).unwrap();
    repository_in(&root).await;
    assert!(!half_made(&root) && !half_made(&tree));
    std::fs::create_dir(&tree).unwrap();
    assert!(half_made(&tree));
    add_worktree(&root, &tree, "work", None).await.unwrap();
    assert!(!half_made(&tree) && tree.join("file").exists());

    // What Git leaves behind if it is ended before the files are there.
    let own = root.join(".git/worktrees/tree");
    std::fs::write(own.join("locked"), "initializing\n").unwrap();
    std::fs::remove_file(own.join("index")).unwrap();
    std::fs::remove_file(tree.join("file")).unwrap();
    assert!(half_made(&tree));
    add_worktree(&root, &tree, "work", None).await.unwrap();
    assert!(!half_made(&tree) && tree.join("file").exists());

    // The user may have locked it for a reason of their own.
    say(&root, &["worktree", "lock", "--reason", "on a stick", &tree.to_string_lossy()]).await;
    assert!(!half_made(&tree));
}

#[tokio::test]
async fn files_are_listed_without_ignored_and_deleted_ones() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path();
    assert_eq!(files(folder).await.unwrap(), None);
    repository_in(folder).await;
    std::fs::create_dir(folder.join("src")).unwrap();
    for (path, text) in [(".gitignore", "*.log"), ("a.log", ""), ("src/für dich", "")] {
        std::fs::write(folder.join(path), text).unwrap();
    }
    let paths = |it: &[&str]| Some(it.iter().map(|it| (*it).to_owned()).collect::<Vec<_>>());
    assert_eq!(files(folder).await.unwrap(), paths(&[".gitignore", "file", "src/für dich"]));
    std::fs::remove_file(folder.join("file")).unwrap();
    assert_eq!(files(folder).await.unwrap(), paths(&[".gitignore", "src/für dich"]));
    // From a folder inside it, only what is in there.
    assert_eq!(files(&folder.join("src")).await.unwrap(), paths(&["für dich"]));
}

#[tokio::test]
async fn words_are_found_in_all_files_that_are_not_ignored() {
    let dir = tempfile::tempdir().unwrap();
    let write = |path: &str, text: &str| {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("1 ä.txt", "no\nThe Word.\r\n");
    write("sub/b", "word word\nword\nword\n");
    write("image", "word\0");
    write("ignored", "word");
    let find = async |words: &str, most, each| {
        let found = search(dir.path(), words, Strictly::default(), most, each).await.unwrap();
        let (lines, more) = found.unwrap();
        let said = lines.into_iter().map(|it| format!("{}|{}|{}", it.path, it.number, it.text));
        (said.collect::<Vec<_>>(), more)
    };
    let first = "1 ä.txt|2|The Word.";
    let all = |it: &[&str]| it.iter().map(|it| (*it).to_owned()).collect::<Vec<_>>();
    let outside = find("word", 10, 10).await;
    assert_eq!(outside.0.len(), 5);
    assert!(outside.0.contains(&"ignored|1|word".to_owned()));

    repository_in(dir.path()).await;
    write(".gitignore", "ignored\n");
    say(dir.path(), &["config", "grep.column", "true"]).await;
    let lines = [first, "sub/b|1|word word", "sub/b|2|word", "sub/b|3|word"];
    assert_eq!(find("word", 10, 10).await, (all(&lines), false));
    assert_eq!(find("word", 4, 10).await, (all(&lines), false));
    assert_eq!(find("word", 2, 10).await, (all(&lines[..2]), true));
    assert_eq!(find("word", 10, 1).await, (all(&lines[..2]), true));
    // Nothing is taken for an option or a pattern.
    for words in ["", " ", "-v", "w.rd", "--untracked\nword"] {
        assert_eq!(find(words, 10, 10).await, (Vec::new(), false), "{words}");
    }
}

#[tokio::test]
async fn words_are_found_as_strictly_as_wanted() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a"), "Word words\näö WORD 12\nsword\n").unwrap();
    let find = async |words: &str, how: Strictly| {
        let found = search(dir.path(), words, how, 10, 10).await.unwrap()?;
        let marks = |it: Line| it.marks.into_iter().map(move |mark| (it.number, mark.start, mark.end));
        Some(found.0.into_iter().flat_map(marks).collect::<Vec<_>>())
    };
    let any = Strictly::default();
    assert_eq!(find("word", any).await, Some(vec![(1, 0, 4), (1, 5, 9), (2, 5, 9), (3, 1, 5)]));
    assert_eq!(find("word", Strictly { case: true, ..any }).await, Some(vec![(1, 5, 9), (3, 1, 5)]));
    assert_eq!(find("word", Strictly { whole: true, ..any }).await, Some(vec![(1, 0, 4), (2, 5, 9)]));
    let pattern = Strictly { pattern: true, ..any };
    assert_eq!(find("d [0-9]+$", pattern).await, Some(vec![(2, 8, 12)]));
    assert_eq!((find("(", pattern).await, find("(", any).await), (None, Some(Vec::new())));
}

#[tokio::test]
async fn a_worktree_that_was_left_over_goes_once_that_is_wanted() {
    let dir = tempfile::tempdir().unwrap();
    let (root, tree) = (dir.path().join("project"), dir.path().join("tree"));
    std::fs::create_dir(&root).unwrap();
    repository_in(&root).await;
    add_worktree(&root, &tree, "work", None).await.unwrap();
    std::fs::write(tree.join("idea"), "").unwrap();
    assert_eq!(remove_leftover(&tree, false).await.unwrap(), ["idea"]);
    std::fs::remove_file(tree.join("idea")).unwrap();
    assert!(remove_leftover(&tree, false).await.unwrap().is_empty());
    assert!(!tree.exists());

    // Without its repository, nobody knows what is saved.
    add_worktree(&root, &tree, "work", None).await.unwrap();
    std::fs::rename(&root, dir.path().join("elsewhere")).unwrap();
    let lost = remove_leftover(&tree, false).await.unwrap();
    assert!(!lost.is_empty() && lost.iter().all(|it| it != ".git"), "{lost:?}");
    assert!(tree.exists());
    assert!(remove_leftover(&tree, true).await.unwrap().is_empty());
    assert!(!tree.exists());
}

#[tokio::test]
async fn a_worktree_starts_with_the_files_of_a_checkpoint() {
    let dir = tempfile::tempdir().unwrap();
    let (root, tree) = (dir.path().join("project"), dir.path().join("tree"));
    std::fs::create_dir(&root).unwrap();
    repository_in(&root).await;
    let first = say(&root, &["rev-parse", "HEAD"]).await;
    std::fs::write(root.join("file"), "staged").unwrap();
    say(&root, &["add", "file"]).await;
    std::fs::write(root.join("file"), "two").unwrap();
    std::fs::write(root.join("new"), "new").unwrap();
    checkpoint(&root, "refs/crucible/a").await.unwrap();
    std::fs::write(root.join("file"), "three").unwrap();
    std::fs::remove_file(root.join("new")).unwrap();
    say(&root, &["commit", "--quiet", "--all", "--message", "second"]).await;

    let read = |folder: &Path, name: &str| std::fs::read_to_string(folder.join(name)).ok();
    let make = || add_worktree_from(&root, &tree, "work", "refs/crucible/a");
    make().await.unwrap();
    for again in [false, true] {
        assert_eq!(read(&tree, "file").as_deref(), Some("two"), "{again}");
        assert_eq!(read(&tree, "new").as_deref(), Some("new"), "{again}");
        assert_eq!(say(&tree, &["show", ":file"]).await, "staged");
        assert_eq!(say(&tree, &["rev-parse", "HEAD"]).await, first);
        assert!(!half_made(&tree));
        // Interrupted before the files were there.
        say(&tree, &["reset", "--quiet", "--hard"]).await;
        std::fs::remove_file(tree.join("new")).unwrap();
        say(&root, &["worktree", "lock", "--reason", UNFINISHED, &tree.to_string_lossy()]).await;
        assert!(half_made(&tree));
        make().await.unwrap();
    }
    assert_eq!(read(&root, "file").as_deref(), Some("three"));
    assert_eq!(say(&root, &["status", "--porcelain"]).await, "");

    // Made again later, it has what was committed in it.
    say(&tree, &["add", "--all"]).await;
    say(&tree, &["rm", "--quiet", "--cached", "new"]).await;
    say(&tree, &["commit", "--quiet", "--message", "third"]).await;
    assert!(remove_worktree(&root, &tree, true).await.unwrap().is_empty());
    make().await.unwrap();
    assert_eq!((read(&tree, "file").as_deref(), read(&tree, "new")), (Some("two"), None));

    let other = dir.path().join("other");
    let error = add_worktree_from(&root, &other, "other", "refs/crucible/gone").await.unwrap_err();
    assert!(error.to_string().contains("no longer kept") && !other.exists(), "{error}");
}

#[tokio::test]
async fn changes_are_carried_as_a_whole_or_not_at_all() {
    let dir = tempfile::tempdir().unwrap();
    let (root, tree) = (dir.path().join("root"), dir.path().join("tree"));
    std::fs::create_dir(&root).unwrap();
    repository_in(&root).await;
    std::fs::write(root.join(".gitignore"), "secret\n").unwrap();
    say(&root, &["add", "."]).await;
    say(&root, &["commit", "--quiet", "--message", "second"]).await;
    add_worktree(&root, &tree, "work", None).await.unwrap();
    // Nothing to carry.
    carry(&root, &tree).await.unwrap();

    std::fs::write(root.join("file"), [0, 159, 146, 150, b'\n', 0]).unwrap();
    std::fs::write(root.join("new"), "new").unwrap();
    std::fs::write(root.join("secret"), "key").unwrap();
    say(&root, &["add", "new"]).await;
    let before = say(&root, &["status", "--porcelain"]).await;
    std::fs::write(tree.join("new"), "theirs").unwrap();
    let refused = carry(&root, &tree).await.unwrap_err();
    assert_eq!(refused.downcast_ref(), Some(&Refusal::NoFit));
    assert_eq!(std::fs::read_to_string(tree.join("file")).unwrap(), "one");
    assert_eq!(std::fs::read_to_string(tree.join("new")).unwrap(), "theirs");

    std::fs::remove_file(tree.join("new")).unwrap();
    carry(&root, &tree).await.unwrap();
    for name in ["file", "new"] {
        assert_eq!(std::fs::read(tree.join(name)).unwrap(), std::fs::read(root.join(name)).unwrap());
    }
    assert!(!tree.join("secret").exists());
    assert_eq!(say(&root, &["status", "--porcelain"]).await, before);
}

#[tokio::test]
async fn a_look_does_not_write_the_index() {
    let dir = tempfile::tempdir().unwrap();
    repository_in(dir.path()).await;
    // The file is as it was, only its time is another. Git would note that in the index, and hold its lock for
    // it, so that a commit at the same moment fails.
    let hour = std::time::Duration::from_secs(3600);
    let file = std::fs::File::options().write(true).open(dir.path().join("file")).unwrap();
    file.set_modified(std::time::SystemTime::now() - hour).unwrap();
    drop(file);
    let index = || std::fs::read(dir.path().join(".git/index")).unwrap();
    let before = index();

    assert!(!outgoing(dir.path()).await.unwrap().uncommitted);
    assert!(before == index(), "the index was written");
}

/// A server, and two computers that cloned from it.
async fn two_clones(dir: &Path) -> (PathBuf, PathBuf) {
    let first = dir.join("first");
    std::fs::create_dir_all(&first).unwrap();
    repository_in(&first).await;
    let server = dir.join("server.git");
    say(dir, &["clone", "--quiet", "--bare", first.to_str().unwrap(), server.to_str().unwrap()]).await;
    let (here, there) = (dir.join("here"), dir.join("there"));
    for folder in [&here, &there] {
        say(dir, &["clone", "--quiet", server.to_str().unwrap(), folder.to_str().unwrap()]).await;
        for (name, value) in [("user.name", "Test"), ("user.email", "test@example.invalid")] {
            say(folder, &["config", name, value]).await;
        }
        say(folder, &["config", "commit.gpgsign", "false"]).await;
    }
    (here, there)
}

#[tokio::test]
async fn work_moves_to_another_computer_with_its_commits_and_what_is_not_committed() {
    let dir = tempfile::tempdir().unwrap();
    let (here, there) = two_clones(dir.path()).await;
    let tree = dir.path().join("tree-here");
    add_worktree(&here, &tree, "feature", None).await.unwrap();
    std::fs::write(tree.join(".gitignore"), ".env\n").unwrap();
    std::fs::write(tree.join("file"), "two").unwrap();
    say(&tree, &["commit", "--quiet", "--all", "--message", "second"]).await;
    say(&tree, &["add", ".gitignore"]).await;
    say(&tree, &["commit", "--quiet", "--message", "ignore"]).await;
    std::fs::write(tree.join("file"), "three").unwrap();
    std::fs::write(tree.join("new"), [0u8, 1, 2, 255]).unwrap();
    std::fs::write(tree.join(".env"), "SECRET=1").unwrap();
    let before = say(&tree, &["status", "--porcelain"]).await;
    let packed = pack(&tree, Some("main")).await.unwrap();
    // Packing changes nothing where the work was.
    assert_eq!(say(&tree, &["status", "--porcelain"]).await, before);
    assert_eq!(packed.commits, 2);
    assert_eq!(packed.base, say(&here, &["rev-parse", "origin/main"]).await);
    assert_eq!(packed.files, [".gitignore", "file", "new"]);
    let sum = packed.sum().await.unwrap();
    assert_eq!(sum, packed.clone().sum().await.unwrap());
    let changed = Packed { patch: b"other".to_vec(), ..packed.clone() };
    assert_ne!(sum, changed.sum().await.unwrap());

    let moved = dir.path().join("tree-there");
    unpack(&there, &moved, "feature", &packed).await.unwrap();
    assert_eq!(say(&moved, &["rev-parse", "HEAD"]).await, packed.head);
    assert_eq!(std::fs::read_to_string(moved.join("file")).unwrap(), "three");
    assert_eq!(std::fs::read(moved.join("new")).unwrap(), [0u8, 1, 2, 255]);
    // What Git ignores, such as secrets, stays behind.
    assert!(!moved.join(".env").exists());
    // A branch of that name is not taken over.
    let again = unpack(&there, &dir.path().join("tree-again"), "feature", &packed).await.unwrap_err();
    assert_eq!(again.downcast_ref::<Refusal>(), Some(&Refusal::Taken));
}

#[tokio::test]
async fn work_without_commits_of_its_own_moves_too_and_a_start_nobody_knows_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (here, there) = two_clones(dir.path()).await;
    std::fs::write(here.join("file"), "changed").unwrap();
    let packed = pack(&here, None).await.unwrap();
    assert_eq!((packed.commits, packed.bundle.is_empty()), (0, true));
    let moved = dir.path().join("tree-there");
    unpack(&there, &moved, "go-on", &packed).await.unwrap();
    assert_eq!(std::fs::read_to_string(moved.join("file")).unwrap(), "changed");

    let unknown = Packed { base: "0123456789abcdef0123456789abcdef01234567".into(), ..packed };
    let refused = unpack(&there, &dir.path().join("tree-unknown"), "other", &unknown).await.unwrap_err();
    assert_eq!(refused.downcast_ref::<Refusal>(), Some(&Refusal::NoStart));
}

#[tokio::test]
async fn a_folder_becomes_a_repository_that_takes_its_first_commit() {
    let dir = tempfile::tempdir().unwrap();
    init(dir.path()).await.unwrap();
    assert_eq!(repository(dir.path()).await.unwrap(), None);
    std::fs::write(dir.path().join("file"), "one").unwrap();
    std::fs::write(dir.path().join("other"), "two").unwrap();
    let found = outgoing(dir.path()).await.unwrap();
    assert!(found.fresh && found.uncommitted && found.commits.is_empty(), "{found:?}");
    assert_eq!(touched(dir.path()).await.unwrap().len(), 2);
    for (name, value) in [("user.name", "Test"), ("user.email", "test@example.invalid")] {
        say(dir.path(), &["config", name, value]).await;
    }
    commit_some(dir.path(), "Add a file", &["file".to_owned()], &nobody).await.unwrap();
    let found = outgoing(dir.path()).await.unwrap();
    assert!(!found.fresh && found.uncommitted && found.commits.len() == 1, "{found:?}");
    assert!(init(&dir.path().join("missing")).await.is_err());
}
