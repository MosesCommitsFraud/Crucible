//! What the menus of the sidebar's rows do.

use super::*;
use crate::deleting::{Deleting, Doom};
use crate::overview::{Order, Section};

const HOUR: Time = 3_600_000;

/// Starts a thread and waits until it is done.
fn thread(window: &mut Window, text: &str) -> ThreadId {
    window.new_thread();
    window.send(text);
    window.until(|app| app.thread().is_some() && !app.chat.working());
    let id = window.rt.state.open.unwrap();
    window.until(|app| app.state.turns.get(&id).is_some_and(|it| !it.state.is_active()));
    window.settle();
    id
}

/// Opens the menu of a row and chooses what the keys lead to.
fn choose(window: &mut Window, thread: ThreadId, keys: &[&str]) {
    window.settle();
    window.click_secondary(&format!("/{thread}"));
    for key in keys {
        window.click(&format!("/rows/{key}"));
        window.settle();
    }
}

fn there(window: &Window, key: &str) -> bool {
    window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with(&format!("/{key}")))
}

/// In a repository, so that threads can have worktrees.
fn repository(folder: &Path) {
    git(folder, &["init", "--quiet", "--initial-branch", "main"]);
    git(folder, &["commit", "--quiet", "--allow-empty", "--message", "first"]);
}

#[test]
fn a_thread_is_deleted_only_after_asking() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        let [one, two] = ["say one", "say two"].map(|it| thread(&mut window, it));
        *window.rt.state.draft_mut() = TextEdit::new("not sent");

        choose(&mut window, two, &["delete"]);
        assert!(window.shows(&texts().delete_named.replace("{}", "say two")));
        window.click("/buttons/cancel");
        window.settle();
        assert_eq!((&window.rt.state.deleting, window.rt.state.state.threads.len()), (&None, 2));

        // The one beside it is opened, and nothing is left of the other.
        choose(&mut window, two, &["delete"]);
        window.click("/buttons/act");
        window.until(|app| !app.state.threads.contains_key(&two));
        window.settle();
        assert_eq!(window.rt.state.open, Some(one));
        assert_eq!(window.rt.state.draft().text, "");
        assert!(!window.shows("say two"));
        assert_eq!((&window.rt.state.deleting, &window.rt.state.problem), (&None, &None));
    });
}

#[test]
fn an_agent_stops_before_its_thread_is_deleted() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        window.new_thread();
        window.send("wait");
        window.until(|app| app.open.is_some_and(|it| app.state.active_turn(it).is_some()));
        let id = window.rt.state.open.unwrap();
        // What would put it away waits for the agent, deleting it does not.
        choose(&mut window, id, &["settle"]);
        assert_eq!(window.rt.state.state.threads[&id].state, ThreadState::Active);
        window.rt.update(|app, _| app.list.menu = None);
        choose(&mut window, id, &["delete"]);
        window.click("/buttons/act");
        assert_eq!(window.rt.state.doomed.get(&id), Some(&Doom::Stops { tree: false }));
        window.until(|app| app.state.threads.is_empty());
        assert!(window.rt.state.doomed.is_empty());
        assert_eq!(window.rt.state.problem, None);
    });
}

#[test]
fn a_worktree_goes_with_its_last_thread_if_the_user_wants() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        repository(folder.path());
        let mut window = Window::in_project(profile, folder.path());
        window.until(|app| app.repository().is_some());
        let [kept, lost, unsaved] = ["say one", "say two", "say three"].map(|text| {
            window.new_thread();
            window.rt.state.apart = true;
            window.send(text);
            window.until(|app| app.thread().is_some_and(|it| it.branch.is_some()) && !app.chat.working());
            let id = window.rt.state.open.unwrap();
            window.until(|app| app.state.turns.get(&id).is_some_and(|it| !it.state.is_active()));
            window.settle();
            id
        });
        let tree = |window: &Window, id| PathBuf::from(&window.rt.state.state.threads[&id].workdir);
        let [stays, goes, draft] = [kept, lost, unsaved].map(|it| tree(&window, it));

        choose(&mut window, kept, &["delete"]);
        window.click("/buttons/act");
        window.settle();
        assert_eq!(window.rt.state.deleting, Some(Deleting::Trees([kept].into())));
        assert!(window.shows(texts().delete_tree));
        window.click("/buttons/cancel");
        window.until(|app| !app.state.threads.contains_key(&kept));
        assert!(stays.is_dir());

        choose(&mut window, lost, &["delete"]);
        window.click("/buttons/act");
        window.settle();
        window.click("/buttons/act");
        window.until(|app| !app.state.threads.contains_key(&lost));
        // The thread goes either way, but the user is told if its worktree stays.
        assert_eq!(window.rt.state.problem, None);
        assert!(!goes.exists());

        // What is not saved in it is asked about once more, and the thread goes either way.
        std::fs::write(draft.join("draft"), "").unwrap();
        choose(&mut window, unsaved, &["delete"]);
        window.click("/buttons/act");
        window.settle();
        window.click("/buttons/act");
        window.until(|app| app.unsaved.is_some());
        window.settle();
        window.click("/buttons/cancel");
        window.until(|app| app.state.threads.is_empty());
        assert!(draft.join("draft").exists());
        assert_eq!(window.rt.state.problem, None);
    });
}

#[test]
fn a_thread_deleted_elsewhere_leaves_nothing_open() {
    let mut window = Window::new(|app| *app = scene("harbor-menu"));
    let (menu, open) = (window.rt.state.list.menu.unwrap().0, window.rt.state.open.unwrap());
    window.rt.update(|app, _| {
        app.thread_is_gone(menu);
        app.state.threads.remove(&menu);
    });
    window.settle();
    assert!(window.rt.state.list.menu.is_none() && window.rt.state.open == Some(open));
    window.rt.update(|app, _| {
        app.thread_is_gone(open);
        app.state.threads.remove(&open);
    });
    window.settle();
    assert!(window.rt.state.open.is_some_and(|it| window.rt.state.state.threads.contains_key(&it)));
}

#[test]
fn a_thread_is_out_of_sight_until_its_time_and_comes_back_marked() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        let [one, two] = ["say one", "say two"].map(|it| thread(&mut window, it));
        let snoozed = |app: &App, id: ThreadId| app.state.threads[&id].snoozed_until;

        // The window looks at the clock once a minute.
        let now = clock() - 60_000;
        choose(&mut window, two, &["snooze", "after-60"]);
        window.until(|app| snoozed(app, two).is_some());
        let until = snoozed(&window.rt.state, two).unwrap();
        assert!((now + HOUR..=clock() + HOUR).contains(&until), "{until}");
        assert_eq!(window.rt.state.open, Some(one));
        let shelf = overview::shelf(&window.rt.state, &window.rt.state.state.threads[&two]);
        assert!(shelf == Shelf::Snoozed);
        window.click("/notice/undo");
        window.until(|app| snoozed(app, two).is_none() && app.open == Some(two));

        choose(&mut window, two, &["snooze", "forever"]);
        window.until(|app| snoozed(app, two).is_some());
        window.settle();
        window.click("/line/snoozed");
        window.settle();
        assert!(window.shows("∞"));
        choose(&mut window, two, &["wake"]);
        window.until(|app| snoozed(app, two).is_none());

        // When its time has come it says so until it is opened.
        window.rt.state.snooze(vec![two], clock() + 1000);
        window.until(|app| snoozed(app, two).is_some());
        window.until(|app| snoozed(app, two) < Some(clock()));
        window.rt.update(|app, _| app.now = clock());
        window.settle();
        assert!(window.shows(texts().woke));
        window.click(&format!("/{two}"));
        window.until(|app| snoozed(app, two).is_none());
        window.settle();
        assert!(!window.shows(texts().woke));

        // Its mark can also be taken away without opening it.
        window.rt.state.snooze(vec![two], clock() + 1000);
        window.until(|app| snoozed(app, two).is_some());
        window.until(|app| snoozed(app, two) < Some(clock()));
        window.rt.update(|app, _| app.now = clock());
        window.settle();
        window.click("/end/woke");
        window.until(|app| snoozed(app, two).is_none());
        window.settle();
        assert!(!window.shows(texts().woke) && window.rt.state.open == Some(one));
        assert_eq!(window.rt.state.problem, None);
    });
}

#[test]
fn a_time_of_ones_own_is_taken_only_if_it_is_to_come() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        let id = thread(&mut window, "say one");
        choose(&mut window, id, &["snooze", "custom"]);
        assert!(window.shows(texts().custom_snooze));
        window.click_text(texts().snooze_duration);
        window.settle();
        window.click("/snooze-amount/value/input");
        window.command('a');
        window.press(Key::Text("0".into()));
        window.press(Key::Enter);
        window.settle();
        assert!(window.shows(texts().not_a_duration) && window.rt.state.snoozing.is_some());
        window.command('a');
        window.press(Key::Text("3".into()));
        let now = clock();
        window.click("/buttons/act");
        window.until(|app| app.state.threads[&id].snoozed_until.is_some());
        assert!(window.rt.state.snoozing.is_none());
        let until = window.rt.state.state.threads[&id].snoozed_until.unwrap();
        assert!((now + 3 * HOUR..=clock() + 3 * HOUR).contains(&until), "{until}");
    });
}

#[test]
fn a_new_name_is_kept_unless_it_is_given_up() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        let [one, two] = ["say one", "say two"].map(|it| thread(&mut window, it));
        let title = |app: &App| app.state.threads[&one].title.clone();

        choose(&mut window, one, &["rename"]);
        window.press(Key::Text("Other".into()));
        window.press(Key::Escape);
        window.settle();
        assert!(window.rt.state.list.renaming.is_none());
        assert_eq!(title(&window.rt.state), "say one");

        // Pressing elsewhere takes it like Enter, and an empty one is none.
        choose(&mut window, one, &["rename"]);
        window.press(Key::Text("First".into()));
        window.click(&format!("/{two}"));
        window.until(|app| title(app) == "First");
        assert!(window.rt.state.list.renaming.is_none());
        choose(&mut window, one, &["rename"]);
        window.press(Key::Text(" ".into()));
        window.press(Key::Enter);
        window.settle();
        assert_eq!(title(&window.rt.state), "First");
        assert_eq!(window.rt.state.problem, None);
    });
}

#[test]
fn the_menu_of_marked_threads_does_it_with_all_of_them() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        let [one, two, three] = ["say one", "say two", "say three"].map(|it| thread(&mut window, it));
        let mark = |window: &mut Window| {
            window.settle();
            window.click_holding(&format!("/{one}"), Mods::CMD);
            window.click_holding(&format!("/{two}"), Mods::CMD);
        };
        mark(&mut window);
        choose(&mut window, one, &[]);
        assert!(window.shows(&format!("{} (2)", texts().settle_them)) && !there(&window, "rename"));
        window.click("/rows/settle");
        let states = |app: &App| [one, two].map(|it| app.state.threads[&it].state);
        window.until(|app| states(app) == [ThreadState::Settled; 2]);
        assert!(!window.rt.state.list.marks.any());
        window.settle();
        window.click("/notice/undo");
        window.until(|app| states(app) == [ThreadState::Active; 2]);

        // Another one's menu is about that one alone.
        mark(&mut window);
        choose(&mut window, three, &[]);
        assert!(there(&window, "rename"));
        window.press(Key::Escape);

        window.rt.update(|app, _| app.list.marks.clear());
        mark(&mut window);
        choose(&mut window, two, &["delete"]);
        assert!(window.shows(&(texts().delete_threads)(2)));
        window.click("/buttons/act");
        window.until(|app| app.state.threads.keys().eq([&three]));
        assert_eq!(window.rt.state.problem, None);
    });
}

#[test]
fn a_thread_can_be_kept_from_settling_alone() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        let id = thread(&mut window, "say one");
        choose(&mut window, id, &["settling", "never"]);
        window.until(|app| app.state.threads[&id].stays);
        choose(&mut window, id, &["settling", "as-settings-say"]);
        window.until(|app| !app.state.threads[&id].stays);
    });
}

#[test]
fn what_was_put_away_is_said_for_a_moment() {
    let mut window = Window::new(|app| *app = scene("harbor"));
    let id = window.rt.state.open.unwrap();
    window.rt.update(|app, _| app.put_away(Notice::Settled(vec![id], None)));
    window.settle();
    assert!(there(&window, "notice"));
    window.rt.update(|app, _| app.list.noticed = app.list.noticed.map(|it| it - 6_000));
    window.settle();
    assert!(!there(&window, "notice"));
}

#[test]
fn settled_threads_are_found_on_a_page_of_their_own() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        let [one, two, three] =
            ["say apples", "Pears\nsay quinces", "say plums"].map(|it| thread(&mut window, it));
        window.rt.state.settle_all(vec![one, two]);
        window.until(|app| [one, two].iter().all(|it| app.state.threads[it].state == ThreadState::Settled));
        assert_eq!(window.rt.state.open, Some(three));
        window.settle();
        window.click("/line/settled");
        window.settle();
        window.click("/settled/all");
        window.settle();
        let listed = |window: &Window| -> Vec<_> {
            crate::settled::listed(&window.rt.state).0.iter().map(|it| it.thread.id).collect()
        };
        assert_eq!(listed(&window).len(), 2);

        // By its name at once, by what was said in it once the daemon has looked.
        window.click("/settled-search");
        window.press(Key::Text("apples".into()));
        window.settle();
        assert_eq!(listed(&window), [one]);
        window.command('a');
        window.press(Key::Text("quinces".into()));
        window.wait("hit", |window| listed(window) == [two]);
        window.settle();
        window.click(&format!("/settled-page/center/middle/found/{two}"));
        assert_eq!(window.rt.state.open, Some(two));

        // The way back leads to the page as it was, and from there to where one came from.
        window.rt.state.go_to_last();
        window.settle();
        assert!(window.rt.state.board.is_some() && listed(&window) == [two]);
        window.press(Key::Escape);
        window.click("/line/back");
        window.settle();
        assert!(window.rt.state.board.is_none());
        assert_eq!(window.rt.state.problem, None);
    });
}

#[test]
fn a_search_among_settled_threads_begins_anew_with_other_filters() {
    let mut window = Window::new(|app| *app = scene("harbor-settled"));
    window.settle();
    let thread = crate::settled::listed(&window.rt.state).0[0].thread.id;
    window.rt.update(move |app, _| {
        app.settled.search = TextEdit::new("somewhere");
        app.settled.asked = true;
    });
    window.settle();
    window.click("/settled-by-2-trigger");
    window.settle();
    window.click("/rows/2");
    window.settle();
    let line = crucible_proto::SaidLine {
        thread,
        item: crucible_proto::ItemId::new(),
        text: "somewhere".into(),
        own: false,
    };
    let said = crucible_proto::Said { lines: vec![line], cut: false };
    window.rt.update(move |app, _| app.settled_found("somewhere".into(), said));
    assert!(crate::settled::listed(&window.rt.state).0.is_empty(), "it was asked for with other filters");
}

#[test]
fn the_filters_of_the_settled_threads_leave_what_they_name() {
    let mut window = Window::new(|app| *app = scene("harbor-settled"));
    window.settle();
    let listed = |window: &Window| crate::settled::listed(&window.rt.state).0.len();
    assert_eq!(listed(&window), 3);
    // Those of the last week, then those that are older than three months.
    for (choice, left) in [("1", 3), ("4", 0)] {
        window.click("/settled-by-1-trigger");
        window.settle();
        window.click(&format!("/rows/{choice}"));
        window.settle();
        assert_eq!(listed(&window), left);
    }
    assert!(window.shows(texts().none_match));
    window.click("/clear");
    window.settle();
    assert_eq!(listed(&window), 3);

    // One of them has a pull request.
    let thread = crate::settled::listed(&window.rt.state).0[0].thread.id;
    window.rt.update(move |app, _| {
        app.list.pulls.clear();
        app.state.threads.get_mut(&thread).unwrap().branch = Some("fix/it".into());
        app.list.pulls.insert(thread, crucible_proto::Pull { number: 7, ..Default::default() });
    });
    for (choice, left) in [("1", 1), ("2", 2), ("0", 3)] {
        window.click("/settled-by-2-trigger");
        window.settle();
        window.click(&format!("/rows/{choice}"));
        window.settle();
        assert_eq!(listed(&window), left);
    }

    let project = window.rt.state.state.projects.values().find(|it| it.name == "harbor").unwrap().id;
    window.click("/settled-by-0-trigger");
    window.settle();
    window.click(&format!("/rows/{project}"));
    window.settle();
    assert_eq!(listed(&window), 1);
}

#[test]
fn open_shelves_and_seen_pull_requests_are_there_after_a_restart() {
    let folder = tempfile::tempdir().unwrap();
    let mut window = Window::sized((1280.0, 1400.0), |app| {
        *app = scene("harbor");
        app.remember(folder.path()).unwrap();
    });
    window.settle();
    assert!(!window.rt.state.list.pulls.is_empty() && !window.rt.state.list.settled);
    window.click("/line/settled");
    window.rt.update(|app, _| app.save());
    let mut later = App::new();
    later.remember(folder.path()).unwrap();
    assert_eq!((later.list.settled, later.list.snoozed), (true, false));
    assert_eq!(later.list.pulls, window.rt.state.list.pulls);
}

#[test]
fn projects_go_by_what_was_written_last_until_they_are_dragged() {
    let mut window = Window::new(|app| *app = scene("harbor"));
    let names = |window: &Window| -> Vec<String> {
        overview::projects(&window.rt.state).iter().map(|it| it.name.clone()).collect()
    };
    let first = names(&window);
    // Whoever writes in the last one brings it to the top.
    let last = overview::projects(&window.rt.state).last().unwrap().id;
    let thread = overview::of_project(&window.rt.state, last)[0].id;
    let now = window.rt.state.now;
    let turn = window.rt.state.state.turns.values().next().unwrap().clone();
    window.rt.update(move |app, _| {
        app.state.turns.insert(thread, Turn { thread, started: now, ..turn });
    });
    window.settle();
    assert_eq!(names(&window)[0], *first.last().unwrap());

    let shown = names(&window);
    let [one, two] = [0, 1].map(|it| overview::projects(&window.rt.state)[it].id);
    window.drag(&format!("/{one}/heading"), &format!("/{two}"), 0.9);
    assert_eq!(window.rt.state.list.order, Order::Own);
    assert_eq!(names(&window)[..3], [shown[1].clone(), shown[0].clone(), shown[2].clone()]);
    window.rt.state.order_projects(Order::Written);
    assert_eq!(names(&window), shown);
}

#[test]
fn a_part_of_the_list_shows_only_how_many_threads_it_has_once_it_is_folded() {
    let mut window = Window::sized((1280.0, 1400.0), |app| *app = scene("harbor-flat"));
    window.settle();
    let works = titled(&window.rt.state, "Dark mode").id;
    let row = format!("/working/rows/{works}");
    let shown = |window: &Window| window.rt.elements().iter().any(|it| !it.exiting && it.path.contains(&row));
    assert!(shown(&window) && overview::listed(&window.rt.state).iter().any(|it| it.id == works));
    window.click("/working/heading");
    window.settle();
    assert!(!shown(&window) && !overview::listed(&window.rt.state).iter().any(|it| it.id == works));
    // The open one stays in sight.
    window.rt.update(move |app, _| app.open(works));
    window.settle();
    assert!(shown(&window));

    window.rt.update(|app, _| app.settings.folds_working = false);
    window.settle();
    let [.., (idle, threads)] = overview::sections(&window.rt.state);
    assert!(!shown(&window) && idle == Section::Idle && threads.iter().any(|it| it.id == works));
}

#[test]
fn the_card_beside_a_row_says_what_is_the_matter_with_its_thread() {
    use crucible_proto::{Terminal, TerminalId, TerminalPlace, Turn, TurnId, TurnState};

    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor-drifted"));
    window.settle();
    let id = window.rt.state.open.unwrap();
    let point = |window: &mut Window| {
        window.rt.update(move |app, _| app.list.pointed = Some(id));
        window.settle();
    };
    point(&mut window);
    assert!(window.shows(texts().on_other_branch) && !window.shows(texts().error_occurred));
    let line = |window: &Window, key: &str| there(window, &format!("lines/{key}"));
    assert!(line(&window, "drifted") && !line(&window, "terminals"));
    let high = |end: &str| window.rect("the card", |it| it.path.ends_with(end))[3];
    assert_eq!(high("/thread-card-card"), high("/thread-card-card/#0"), "nothing is empty below a sentence");

    window.rt.update(move |app, _| {
        let known = app.state.turns.values().next().expect("somebody worked").clone();
        app.state.requests.retain(|_, it| it.thread != id);
        let failed = Turn { id: TurnId::new(), thread: id, state: TurnState::Failed, ..known };
        app.state.turns.insert(id, failed);
        app.state.threads.get_mut(&id).unwrap().ran_on = Some("main".into());
        let place = TerminalPlace::Thread { thread: id };
        let one = |ended| Terminal { id: TerminalId::new(), place, title: String::new(), ended, code: None };
        app.terminals_of(None, vec![one(false), one(false), one(true)]);
    });
    point(&mut window);
    assert!(line(&window, "failed") && !line(&window, "drifted"));
    assert!(window.shows(&(texts().terminals_run)(2)));
}

#[test]
fn what_was_to_be_deleted_goes_although_another_window_was_faster() {
    let mut window = Window::new(|app| *app = scene("harbor"));
    window.rt.update(|app, _| {
        let all: Vec<_> = app.state.threads.keys().copied().take(2).collect();
        app.deleting = Some(Deleting::Trees(all.clone().into()));
        app.thread_is_gone(all[0]);
        assert_eq!(app.deleting, Some(Deleting::Trees([all[1]].into())));
        app.thread_is_gone(all[1]);
        assert!(app.deleting.is_none());
    });
}
