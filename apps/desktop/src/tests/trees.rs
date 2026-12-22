//! Where worktrees are made, and when they and other things go.

use crucible_proto::{Clearing, Command, OwnClearing, ProjectId, Reason, Submodules, Trees};
use rune::Key;

use super::{Window, scene, with_daemon};
use crate::settings::Page;
use crate::trees::After;

fn page() -> Window {
    let mut window = Window::sized((1280.0, 2400.0), |app| *app = scene("harbor"));
    window.rt.update(|app, _| {
        app.show_page(Page::Storage);
        app.folds.creation = true;
        app.folds.clearing = true;
    });
    window.settle();
    window
}

fn there(window: &Window, end: &str) -> bool {
    window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with(end))
}

fn project(window: &Window) -> ProjectId {
    *window.rt.state.state.projects.keys().next().unwrap()
}

#[test]
fn a_number_of_days_counts_once_it_is_settled() {
    let mut window = page();
    let idle = |window: &Window| window.rt.state.state.trees.clearing.idle;
    let row = "/clearing/rows/idle";
    // Switched on and left alone, it is off again.
    window.click(&format!("{row}/days/choice"));
    window.settle();
    assert!(there(&window, &format!("{row}/days/amounts")) && idle(&window).is_none());
    window.rt.update(|app, _| app.left_days(After::Idle));
    window.settle();
    assert!(!there(&window, &format!("{row}/days/amounts")) && idle(&window).is_none());

    // The field has the keyboard at once.
    window.click(&format!("{row}/days/choice"));
    window.settle();
    window.press(Key::Enter);
    assert_eq!(idle(&window), Some(8));
    window.settle();
    window.click(&format!("{row}/days/amounts/more"));
    assert_eq!(idle(&window), Some(9));
    window.settle();
    window.click(&format!("{row}/days/choice"));
    assert_eq!(idle(&window), None);

    // On the way to a number nothing counts yet.
    window.settle();
    window.click(&format!("{row}/days/choice"));
    window.settle();
    window.click(&format!("{row}/days/amounts/less"));
    assert_eq!(idle(&window), None);
    window.rt.update(|app, _| app.left_days(After::Idle));
    assert_eq!(idle(&window), Some(7));
}

#[test]
fn a_project_has_rules_of_its_own() {
    let mut window = page();
    let project = project(&window);
    let own = |window: &Window| window.rt.state.state.trees.projects.get(&project).copied();
    window.click("/clearing/rows/deleted/choice");
    window.rt.update(|app, _| app.show_scope(Some(project)));
    window.settle();
    // The folder is the same for all, and so are the rules at first.
    assert!(!there(&window, "/creation/rows/place") && !there(&window, "/clearing/rows/deleted"));
    assert!(!there(&window, "/artifacts") && !there(&window, "/space"));
    window.choose("own-clearing", 2);
    window.settle();
    let taken = Clearing { deleted: true, ..Clearing::default() };
    assert_eq!(own(&window).unwrap().clearing, Some(OwnClearing::Rules(taken)));
    window.click("/clearing/rows/deleted/choice");
    window.click("/clearing/rows/merged/choice");
    let trees = &window.rt.state.state.trees;
    assert!(trees.clearing.deleted && !trees.clearing.merged);
    assert_eq!(trees.of(Some(project)).2, Clearing { merged: true, ..Clearing::default() });
    window.settle();
    window.click("/creation/rows/remote/choice");
    window.choose("submodules", 2);
    let said = own(&window).unwrap();
    assert_eq!((said.remote, said.submodules), (Some(false), Some(Submodules::None)));
    window.settle();
    window.click("/remote/about/named/signs/reset");
    window.click("/submodules/about/named/signs/reset");
    window.settle();
    window.choose("own-clearing", 0);
    assert_eq!(own(&window), None);
}

#[test]
fn nobody_is_asked_about_a_worktree_that_goes_on_its_own() {
    for asks in [true, false] {
        let mut app = scene("harbor");
        app.settings.sure.delete = false;
        let thread = app.state.threads.values_mut().find(|it| it.project.is_some()).unwrap();
        (thread.branch, thread.workdir) = (Some("work".into()), "/trees/work".into());
        let (thread, project) = (thread.id, thread.project.unwrap());
        app.set_trees(|it| it.clearing.deleted = true);
        if asks {
            app.change_own_trees(project, |it| it.clearing = Some(OwnClearing::Never));
        }
        app.ask_to_delete(vec![thread]);
        assert_eq!(app.deleting.is_some(), asks);
    }
}

#[test]
fn the_daemon_keeps_the_rules_and_tidies_up_when_asked() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        window.rt.state.show_page(Page::Storage);
        window.until(|app| app.storage.folders.is_some());
        let place = folder.path().join("trees").to_string_lossy().into_owned();
        window.click("/creation/rows/place/field/folder");
        window.rt.key(rune::KeyEvent::from(Key::Text(place.clone())));
        window.press(Key::Enter);
        window.until(|app| app.state.trees.folder == place);
        window.click("/clear/rows/now/clear");
        assert!(window.rt.state.storage.clearing);
        window.until(|app| !app.storage.clearing && app.storage.cleared.is_some());
        assert_eq!(window.rt.state.problem, None);

        // A folder that is nowhere in particular is not taken.
        window.rt.update(|app, _| {
            app.trees_folder = rune::TextEdit::new("trees");
            app.keep_trees_folder();
        });
        let app = &window.rt.state;
        assert_eq!(app.problem.as_ref().and_then(|it| it.reason), Some(Reason::NoWholePath));
        assert!(app.state.trees.folder == place && app.trees_folder.text == place);
        let usual = Trees::default();
        window.rt.state.run(Command::SetTrees { trees: Box::new(usual) });
        window.until(|app| app.state.trees.folder.is_empty() && app.trees_folder.text.is_empty());
    });
}
