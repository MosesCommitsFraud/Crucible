//! Where a new thread begins: a worktree that is there already, or the branch as the server has it.

use rune::{Key, KeyEvent, Mods, PointerPress, Tx};

use super::{Window, git, scene, texts, with_daemon};
use crate::choice::Of;

/// Another branch cannot be chosen for it.
fn says_worktree(window: &Window) -> bool {
    window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with("/shared-branch"))
}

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
        assert!(!says_worktree(&window));
        window.click("/workspace-menu-trigger");
        window.settle();
        window.click("/previous-worktree");
        window.settle();
        assert!(says_worktree(&window));
        window.send("say two");
        window.until(|app| app.chat.asked().len() == 1 && !app.chat.working());
        let second = window.rt.state.thread().unwrap().clone();
        assert_ne!(first.id, second.id);
        assert_eq!((second.workdir, second.branch), (first.workdir, first.branch));
        assert_eq!(window.rt.state.problem, None);
        // The next one begins as usual again.
        window.rt.update(|app, _| app.new_thread(None));
        assert!(window.rt.state.shared_tree().is_none());

        // Its branch leads there, too, and from an open thread as well.
        let branch = second_branch(&window);
        window.rt.update(|app, _| (app.apart, app.wished) = (false, true));
        choose(&mut window, Of::Branches, &branch);
        assert_eq!(window.rt.state.shared_tree().and_then(|it| it.branch.clone()), Some(branch.clone()));
        window.rt.update(move |app, _| app.open(second.id));
        window.settle();
        choose(&mut window, Of::Beside, "main");
        window.until(|app| app.thread().is_some_and(|it| it.branch.is_none()));
        window.until(|app| app.branch_in_front().is_some_and(|it| it == "main"));
        choose(&mut window, Of::Beside, &branch);
        window.until(|app| app.branch_in_front() == Some(&branch));
        assert_eq!(window.rt.state.problem, None);
    });
}

fn second_branch(window: &Window) -> String {
    window.rt.state.state.threads.values().find_map(|it| it.branch.clone()).unwrap()
}

/// Takes the branch from the list, once it is known.
fn choose(window: &mut Window, of: Of, branch: &str) {
    let name = branch.to_owned();
    window.until(move |app| app.repository_in_front().is_some_and(|it| it.branches.contains(&name)));
    window.rt.update(move |app, tx| app.offer(of, tx));
    window.settle();
    window.press(Key::Text(branch.into()));
    window.settle();
    window.press(Key::Enter);
    window.settle();
}

#[test]
fn another_thread_begins_on_the_branch_of_one_from_its_menu() {
    let texts = texts();
    let mut window = Window::sized((1280.0, 900.0), |app| *app = scene("harbor-details"));
    window.settle();
    let app = &window.rt.state;
    let known = app.state.threads.values().find(|it| it.branch.is_some() && it.project.is_some());
    let known = known.unwrap().clone();
    let branch = known.branch.clone().expect("it has a worktree");
    window.rt.update(move |app, _| app.list.menu = Some((known.id, PointerPress { x: 100.0, y: 200.0 })));
    window.settle();
    assert!(window.shows(&texts.new_thread_on.replacen("{}", &branch, 1)));
    window.click("/new-on-branch");
    window.settle();
    let app = &window.rt.state;
    assert_eq!(app.open, None);
    assert_eq!(app.shared_tree().map(|it| it.id), Some(known.id));
    assert_eq!(app.project(), known.project);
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
