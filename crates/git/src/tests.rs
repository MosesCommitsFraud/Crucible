#![allow(clippy::unwrap_used)]

use super::*;

async fn git(folder: &Path, arguments: &[&str]) -> String {
    let output = run(folder, arguments).await.unwrap();
    assert!(output.status.success(), "{}", text(&output.stderr));
    text(&output.stdout)
}

async fn repository_in(folder: &Path) {
    git(folder, &["init", "--quiet", "--initial-branch", "main"]).await;
    for (name, value) in [("user.name", "Test"), ("user.email", "test@example.invalid")] {
        git(folder, &["config", name, value]).await;
    }
    git(folder, &["config", "commit.gpgsign", "false"]).await;
    std::fs::write(folder.join("file"), "one").unwrap();
    git(folder, &["add", "file"]).await;
    git(folder, &["commit", "--quiet", "--message", "first"]).await;
}

#[tokio::test]
async fn folders_know_their_branch() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(repository(dir.path()).await.unwrap(), None);
    git(dir.path(), &["init", "--quiet", "--initial-branch", "main"]).await;
    // Nothing can branch off before the first commit.
    assert_eq!(repository(dir.path()).await.unwrap(), None);
    repository_in(dir.path()).await;
    assert_eq!(repository(dir.path()).await.unwrap().unwrap().branch.as_deref(), Some("main"));
    git(dir.path(), &["checkout", "--quiet", "--detach"]).await;
    assert_eq!(repository(dir.path()).await.unwrap(), Some(Repository { branch: None }));
}

#[tokio::test]
async fn a_worktree_keeps_its_branch_when_its_folder_is_gone() {
    let dir = tempfile::tempdir().unwrap();
    let (root, tree) = (dir.path().join("project"), dir.path().join("trees/one"));
    std::fs::create_dir(&root).unwrap();
    repository_in(&root).await;
    add_worktree(&root, &tree, "crucible/one").await.unwrap();
    assert_eq!(repository(&tree).await.unwrap().unwrap().branch.as_deref(), Some("crucible/one"));
    std::fs::write(tree.join("file"), "two").unwrap();
    git(&tree, &["commit", "--quiet", "--all", "--message", "second"]).await;
    assert_eq!(std::fs::read_to_string(root.join("file")).unwrap(), "one");

    std::fs::remove_dir_all(&tree).unwrap();
    add_worktree(&root, &tree, "crucible/one").await.unwrap();
    assert_eq!(std::fs::read_to_string(tree.join("file")).unwrap(), "two");
}

#[tokio::test]
async fn a_branch_in_use_and_a_folder_with_content_are_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("project");
    std::fs::create_dir(&root).unwrap();
    repository_in(&root).await;
    let error = add_worktree(&root, &dir.path().join("tree"), "main").await.unwrap_err();
    assert!(error.to_string().contains("already used"), "{error}");

    let full = dir.path().join("full");
    std::fs::create_dir(&full).unwrap();
    std::fs::write(full.join("mine"), "").unwrap();
    add_worktree(&root, &full, "other").await.unwrap_err();
    assert!(full.join("mine").exists());

    for name in ["--force", "a..b", ""] {
        add_worktree(&root, &dir.path().join("named"), name).await.unwrap_err();
    }
}

#[tokio::test]
async fn nothing_unsaved_is_removed_by_accident() {
    let dir = tempfile::tempdir().unwrap();
    let (root, tree) = (dir.path().join("project"), dir.path().join("tree"));
    std::fs::create_dir(&root).unwrap();
    repository_in(&root).await;
    std::fs::write(root.join(".gitignore"), ".env\n").unwrap();
    git(&root, &["add", ".gitignore"]).await;
    git(&root, &["commit", "--quiet", "--message", "ignore"]).await;

    add_worktree(&root, &tree, "work").await.unwrap();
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
    add_worktree(&root, &tree, "work").await.unwrap();
    git(&tree, &["commit", "--quiet", "--allow-empty", "--message", "kept"]).await;
    assert!(unsaved(&tree).await.unwrap().is_empty());
    git(&tree, &["checkout", "--quiet", "--detach"]).await;
    git(&tree, &["commit", "--quiet", "--allow-empty", "--message", "lost"]).await;
    let lost = format!("commit {}", git(&tree, &["rev-parse", "HEAD"]).await);
    assert_eq!(remove_worktree(&root, &tree, false).await.unwrap(), [lost]);
    assert!(tree.exists());
    // The project's own folder is no worktree that could be removed.
    remove_worktree(&root, &root, true).await.unwrap_err();
    assert!(root.join("file").exists());
}
