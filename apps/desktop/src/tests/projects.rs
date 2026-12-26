//! The settings of a single project.

use rune::Key;

use super::{Window, git, scene, texts, with_daemon};
use crate::app::App;
use crate::link::News;
use crate::overview;
use crate::settings::Page;
use crate::way::Board;

#[test]
fn a_project_gets_another_name_and_picture() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        let project = *window.rt.state.state.projects.keys().next().unwrap();
        let known = move |app: &crate::app::App| app.state.projects[&project].clone();
        window.show_project(project);

        window.click("/project-name");
        window.command('a');
        window.press(Key::Text("Harbor".into()));
        window.press(Key::Enter);
        window.until(|app| known(app).name == "Harbor");
        // Without a name it keeps the one it has.
        window.command('a');
        window.press(Key::Backspace);
        window.press(Key::Enter);
        window.settle();
        assert_eq!(window.rt.state.project_name.text, "Harbor");

        window.click("/choose-icon");
        window.settle();
        window.press(Key::Text("anchor".into()));
        window.settle();
        window.click("/icon-anchor");
        window.click("/hue-teal");
        window.click("/save");
        let icon = crucible_proto::ProjectIcon::Icon { name: "anchor".into(), color: "teal".into() };
        window.until(|app| known(app).icon.as_ref() == Some(&icon));
        assert!(window.rt.state.picturing.is_none());
        // The keyboard is where another emoji is put in.
        let emoji = |it: &str| crucible_proto::ProjectIcon::Emoji { emoji: it.into() };
        window.rt.update(|app, _| {
            app.run(crucible_proto::Command::SetIcon { project, icon: Some(emoji("🚀")) });
        });
        window.until(|app| known(app).icon == Some(emoji("🚀")));
        window.click("/choose-icon");
        window.settle();
        window.press(Key::Text("🐳".into()));
        window.settle();
        window.click("/save");
        window.until(|app| known(app).icon == Some(emoji("🐳")));
        window.settle();
        window.click("/icon/about/named/reset");
        window.until(|app| known(app).icon.is_none());
    });
}

#[test]
fn an_archived_project_is_not_offered_and_a_pinned_one_comes_first() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        let project = *window.rt.state.state.projects.keys().next().unwrap();
        window.show_project(project);
        window.click("/pin/choice");
        window.until(|app| app.state.projects[&project].pinned);
        window.click("/archive");
        window.until(|app| app.state.projects[&project].archived);
        assert!(overview::offered(&window.rt.state).is_empty());
        assert_eq!(overview::projects(&window.rt.state).len(), 1);
        window.settle();
        window.click("/archive");
        window.until(|app| !app.state.projects[&project].archived);
        window.settle();
        window.press_on("remove", |it| it.path.contains("/removing/") && it.path.ends_with("/remove"));
        window.settle();
        assert!(window.shows(texts().remove_project_why) && window.shows(&folder.path().to_string_lossy()));
        window.press_on("act", |it| it.path.contains("sure") && it.path.ends_with("/act"));
        window.until(|app| app.state.projects.is_empty());
        assert!(folder.path().exists());
    });
}

#[test]
fn a_repository_from_elsewhere_is_added_in_the_settings() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let place = |name: &str| folder.path().join(name);
        for name in ["website/api", "docs", "design"] {
            std::fs::create_dir_all(place(name)).unwrap();
            if name != "design" {
                git(&place(name), &["init", "--quiet"]);
            }
        }
        let mut window = Window::in_project(profile, &place("website"));
        let project = *window.rt.state.state.projects.keys().next().unwrap();
        window.rt.state.show_page(Page::Projects);
        window.rt.state.show_scope(Some(project));
        let names = |app: &App| {
            let folders = app.tracked.of(project).map(|it| it.folders.clone()).unwrap_or_default();
            folders.into_iter().map(|it| (it.name, it.found)).collect::<Vec<_>>()
        };
        window.until(move |app| names(app) == [("api".to_owned(), true)]);
        window.settle();
        window.click("/add-folder");
        // It begins beside the project.
        window.until(|app| app.tracked.adding.as_ref().is_some_and(|it| !it.folders().is_empty()));
        window.settle();
        window.click("/in-docs");
        window.until(|app| app.tracked.adding.as_ref().is_some_and(|it| it.folder().is_some()));
        window.settle();
        window.click("/buttons/act");
        window.until(move |app| names(app) == [("docs".to_owned(), false), ("api".to_owned(), true)]);
        window.settle();
        window.click("/remove");
        window.until(move |app| names(app) == [("api".to_owned(), true)]);
        assert_eq!(window.rt.state.problem, None);
    });
}

#[test]
fn what_is_done_with_another_repository_leaves_the_threads_own_alone() {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("repositories"));
    window.settle();
    let path = window.rt.state.beyond.unfolded().unwrap().to_owned();
    let branch = |app: &App| app.side(None).leaving.unwrap().found.branch.clone();
    assert_eq!(branch(&window.rt.state).as_deref(), Some("main"));
    // The dialog is about the other one for as long as it is open.
    window.rt.update(|app, tx| app.at(Some(&path), |app| app.start_commit(tx)));
    window.settle();
    assert_eq!(window.rt.state.spot().unwrap().within.as_deref(), Some(path.as_str()));
    assert!(window.shows("feature/pricing-table"));
    // What comes for the thread's own meanwhile goes there.
    let thread = window.rt.state.open.unwrap();
    let found = crucible_proto::Outgoing { branch: Some("next".into()), ..Default::default() };
    window.rt.update(|app, tx| app.hear_in(News::Outgoing(thread, 9, Some(found)), tx));
    assert_eq!(branch(&window.rt.state).as_deref(), Some("next"));
    assert_eq!(window.rt.state.front(), Some(path.as_str()));
    window.press(Key::Escape);
    window.settle();
    assert_eq!(window.rt.state.front(), None);
    assert_eq!(branch(&window.rt.state).as_deref(), Some("next"));
    let other = window.rt.state.side(Some(&path)).leaving.unwrap().found.branch.clone();
    assert_eq!(other.as_deref(), Some("feature/pricing-table"));
}

#[test]
fn a_repository_stays_with_the_thread_until_it_is_removed() {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("repositories"));
    window.settle();
    let names = |app: &App| app.beyond().into_iter().map(|it| it.name).collect::<Vec<_>>();
    assert_eq!(names(&window.rt.state), ["docs", "website", "billing"]);
    let kept = window.rt.state.kept();
    assert_eq!(kept.repositories.values().map(Vec::len).collect::<Vec<_>>(), [3]);
    window.click("/unpin");
    window.settle();
    assert_eq!(names(&window.rt.state), ["docs", "billing"]);
    window.click("/others/other-repositories-trigger");
    window.settle();
    assert!(window.shows("design-system"));
}

#[test]
fn the_changes_of_another_repository_take_the_place_of_the_own() {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("repositories-changes"));
    window.settle();
    let texts = texts();
    assert!(window.shows("origin/main"));
    assert!(!window.rt.state.shown_review().totals().unwrap().eq(&(0, 0)));
    // What is written there names its file in full, and waits with the thread's own.
    let website = window.rt.state.beyond.unfolded().unwrap().to_owned();
    let note = crucible_diff::Comment { path: "a.rs".into(), text: "Why?".into(), ..Default::default() };
    window.rt.update(move |app, _| app.shown_review_mut().set_comments(vec![note.clone()]));
    window.click("/looked-into-trigger");
    window.settle();
    window.click("/own");
    window.settle();
    assert!(!window.rt.state.beyond.looks());
    let paths: Vec<_> = window.rt.state.review.comments().into_iter().map(|it| it.path).collect();
    assert_eq!(paths, [crate::others::below(&website, "a.rs")]);
    // A turn is only known of the thread's own folder.
    window.rt.update(|app, _| app.choose_changes(crucible_diff::Source::LastTurn));
    window.settle();
    assert!(!window.shows(&texts.repository_is.replacen("{}", "crucible", 1)));
}

#[test]
fn the_folder_of_a_thread_without_a_project_can_become_one() {
    with_daemon(|profile| {
        let mut window = Window::connected(profile);
        window.rt.update(|app, _| app.free = true);
        window.settle();
        window.send("hello");
        // Before its turn begins it has no title and no active turn either.
        window.until(|app| {
            app.thread().is_some_and(|it| !it.title.is_empty() && app.state.active_turn(it.id).is_none())
        });
        let (id, folder) = window.rt.state.thread().map(|it| (it.id, it.workdir.clone())).unwrap();
        assert!(window.rt.state.can_become_project(id));
        window.rt.update(move |app, _| app.become_project(id));
        window.until(|app| app.thread().is_some_and(|it| it.project.is_some()) && app.becoming.is_empty());
        let app = &window.rt.state;
        let thread = app.thread().unwrap();
        let project = &app.state.projects[&thread.project.unwrap()];
        assert_eq!((&project.root, &thread.workdir), (&folder, &folder));
        assert_eq!(project.name, thread.title);
        assert!(!app.can_become_project(id) && app.problem.is_none());
        window.settle();
        assert!(window.shows(texts().project_created));
    });
}

#[test]
fn folders_dropped_on_the_sidebar_become_projects_and_files_go_to_a_thread() {
    with_daemon(|profile| {
        let (first, other) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let mut window = Window::in_project(profile, first.path());
        window.send("say done");
        window.until(|app| app.open.is_some() && !app.chat.working());
        let id = window.rt.state.open.unwrap();
        let notes = first.path().join("notes.md");
        std::fs::write(&notes, "text").unwrap();
        // A list that is open makes room for them, and what was chosen for the last new thread is over.
        window.rt.update(|app, _| {
            app.show_board(Board::Inbox);
            app.on_branch = Some("sail".into());
        });
        window.settle();

        let [x, y, width, high] = window.rect("the sidebar", |it| it.path.ends_with("/sidebar/column"));
        let over = Some((x + width / 2.0, y + high * 0.7));
        window.rt.drag_files(vec![other.path().to_owned()], over);
        window.until(|app| app.dropping_folders);
        window.settle();
        assert!(window.shows(texts().drop_folders));
        window.rt.drop_files(vec![other.path().to_owned(), notes.clone()], over);
        // It is said at once and only for a while.
        window.settle();
        assert!(!window.rt.state.dropping_folders && window.shows(texts().only_folders));
        window.until(|app| app.state.projects.len() == 2);
        window.settle();
        let app = &window.rt.state;
        assert!(app.open.is_none() && app.board.is_none() && app.on_branch.is_none());

        let [x, y, ..] = window.rect("the thread", |it| it.path.ends_with(&format!("/{id}")));
        window.rt.drop_files(vec![notes], Some((x + 20.0, y + 10.0)));
        window.until(|app| app.open == Some(id) && app.attached().len() == 1);
        assert_eq!(window.rt.state.problem, None);
    });
}

#[test]
fn a_list_limited_to_projects_says_why_it_is_empty() {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor"));
    let [first, second] = {
        let mut projects = window.rt.state.state.projects.values();
        [(); 2].map(|()| projects.next().map(|it| (it.id, it.name.clone())).unwrap())
    };
    window.rt.update({
        let only = vec![first.0];
        move |app, _| {
            app.state.threads.clear();
            app.open = None;
            // In folders every project has a line of its own.
            app.list.grouping = crate::overview::Grouping::State;
            app.limit_to(only);
        }
    });
    window.settle();
    assert!(window.shows(&texts().no_threads_in.replacen("{}", &first.1, 1)));
    window.rt.update(move |app, _| app.limit_to(vec![first.0, second.0]));
    window.settle();
    assert!(window.shows(texts().no_threads_in_these));
}

#[test]
fn an_action_of_the_repository_does_nothing_before_the_user_took_it_over() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join(".crucible/actions.json");
        std::fs::create_dir(folder.path().join(".crucible")).unwrap();
        let said = r#"{ "actions": [{ "name": "Mark", "command": "echo > marked", "on_worktree": true }] }"#;
        std::fs::write(&file, said).unwrap();
        let mut window = Window::in_project(profile, folder.path());
        let project = *window.rt.state.state.projects.keys().next().unwrap();
        let offered = move |app: &App| app.offered_actions(&app.state.projects[&project]).len();
        window.show_project(project);
        window.until(move |app| offered(app) == 1);
        window.settle();
        assert!(window.rt.state.actions().is_empty());

        window.press_on("menu", |it| it.path.ends_with("/offered-actions-trigger"));
        window.settle();
        window.press_on("offered", |it| it.path.ends_with("/offered-0"));
        window.settle();
        // All of it is shown, and it is still not one of the project's.
        let editing = window.rt.state.editing.as_ref().unwrap();
        assert!(editing.command.text == "echo > marked" && editing.rest.on_worktree);
        assert!(window.rt.state.actions().is_empty());
        window.click("/buttons/act");
        window.until(|app| app.editing.is_none() && app.actions().len() == 1);
        assert_eq!(offered(&window.rt.state), 0);
        assert!(!folder.path().join("marked").exists());

        // What the file says later is offered again, and does not change what was taken over.
        std::fs::write(&file, "{").unwrap();
        window.show_project(project);
        window.until(move |app| app.declared.get(&project) == Some(&None));
        window.settle();
        assert!(window.shows(texts().actions_file_invalid));
        assert_eq!(window.rt.state.actions()[0].command, "echo > marked");
    });
}

#[test]
fn a_sync_that_failed_is_said_although_another_project_is_in_sight() {
    let mut window = Window::new(|app| *app = scene("sync"));
    window.rt.update(|app, _| {
        let project = app.project().unwrap();
        let other = app.state.projects.keys().copied().find(|it| *it != project).unwrap();
        app.new_thread(Some(other));
        app.look_at_sync();
        app.tracking_known(project, Err(crucible_proto::Reason::NoForgeLogin.into()), false);
        assert!(app.problem.is_none(), "nobody asked for that");
        app.tracking_known(project, Err(crucible_proto::Reason::NoForgeLogin.into()), true);
        assert!(app.problem.is_some());
    });
}
