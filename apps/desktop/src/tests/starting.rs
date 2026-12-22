//! Where a new thread begins: a worktree that is there already, or the branch as the server has it.

use rune::{Key, KeyEvent, Mods, Tx};

use super::{Window, git, scene, texts, with_daemon};
use crate::choice::Of;

#[test]
fn a_new_thread_goes_on_in_the_worktree_that_was_worked_in_last() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        git(folder.path(), &["init", "--quiet", "--initial-branch", "main"]);
        git(folder.path(), &["commit", "--quiet", "--allow-empty", "--message", "first"]);
        let mut window = Window::in_project(profile, folder.path());
        window.until(|app| app.repository().is_some());
        window.rt.state.apart = true;
        window.send("say one");
        window.until(|app| app.chat.asked().len() == 1 && !app.chat.working());
        let first = window.rt.state.thread().unwrap().clone();

        window.rt.update(|app, _| app.new_thread(None));
        window.settle();
        assert!(!window.shows(texts().current_worktree));
        window.click("/workspace-menu-trigger");
        window.settle();
        window.click("/previous-worktree");
        window.settle();
        assert!(window.shows(texts().current_worktree));
        window.send("say two");
        window.until(|app| app.chat.asked().len() == 1 && !app.chat.working());
        let second = window.rt.state.thread().unwrap().clone();
        assert_ne!(first.id, second.id);
        assert_eq!((second.workdir, second.branch), (first.workdir, first.branch));
        assert_eq!(window.rt.state.problem, None);
        // The next one begins as usual again.
        window.rt.update(|app, _| app.new_thread(None));
        assert!(window.rt.state.shared_tree().is_none());
    });
}

#[test]
fn a_new_worktree_leaves_the_shared_one() {
    let mut window = Window::new(|app| *app = scene("harbor-new"));
    let mods = Mods { cmd: true, shift: true, ..Mods::default() };
    window.rt.key(KeyEvent { key: Key::Command('l'), mods });
    window.frame();
    let chosen = window.rt.state.shared_tree().expect("a worktree was worked in").id;
    assert_ne!(window.rt.state.previous_tree().map(|it| it.id), Some(chosen));
    window.rt.update(|app, tx| app.toggle_folders(tx));
    window.settle();
    window.click("/new-worktree");
    window.settle();
    assert!(window.rt.state.apart && window.rt.state.shared_tree().is_none());
}

#[test]
fn a_worktree_can_start_at_what_is_here() {
    let mut window = Window::new(|app| {
        *app = scene("harbor-new");
        app.apart = true;
        app.offer(Of::Branches, &mut Tx::default());
    });
    window.settle();
    assert_eq!(window.rt.state.starts_at_server(), Some(true));
    window.click("/from-server");
    window.settle();
    assert_eq!(window.rt.state.starts_at_server(), Some(false));
    window.click("/from-server");
    assert_eq!(window.rt.state.starts_at_server(), Some(true));
    // In the folder of the project there is nothing to start.
    window.rt.update(|app, _| app.apart = false);
    window.settle();
    assert!(!window.shows(texts().trees_remote));
}
