//! Pull requests and issues that threads are linked to.

use super::*;
use crate::link::{IssuesFound, PullsFound};
use crate::way::Board;
use crucible_proto::{LinkKey, LinkedItem};

fn shown(name: &'static str) -> Window {
    let mut window = Window::sized((1440.0, 900.0), move |app| *app = scene(name));
    window.settle();
    window
}

fn there(window: &Window, end: &str) -> bool {
    window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with(end))
}

fn issue(title: &str) -> Issue {
    Issue {
        number: 7,
        title: title.into(),
        url: "https://github.com/a/b/issues/7".into(),
        ..Issue::default()
    }
}

#[test]
fn a_thread_shows_what_it_is_linked_to() {
    let window = shown("harbor-links");
    let texts = texts();
    let project = window.rt.state.project().unwrap();
    for (kind, number) in [("issue", 44), ("pull", 42), ("pull", 38)] {
        assert!(there(&window, &format!("/line-{kind}-{project}-{number}")), "{kind} {number}");
    }
    let counts = format!("{} · {}", (texts.pulls_open_count)(2), (texts.linked_count)(2));
    assert!(window.shows(&counts));

    let mut window = shown("harbor-links-none");
    assert!(window.shows(texts.no_links));
    window.click("/links/link");
    window.settle();
    assert!(window.rt.state.links.linking.is_some());
}

#[test]
fn the_card_of_a_thread_shows_the_first_link_and_the_rest_when_asked() {
    let mut window = shown("harbor-links");
    window.rt.update(|app, _| app.close_beside());
    window.settle();
    let project = window.rt.state.project().unwrap();
    assert!(there(&window, &format!("/linked-issue-{project}-44")));
    let last = format!("/linked-pull-{project}-38");
    assert!(!there(&window, &last));
    window.click("/more-pulls");
    window.settle();
    assert!(there(&window, &last));
}

/// A window with a project and one thread that is open.
fn with_thread(test: impl FnOnce(&mut Window, ProjectId, ThreadId)) {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        window.rt.state.issue_list.held = true;
        let project = window.rt.state.project().unwrap();
        window.send("say one");
        window.until(|app| app.thread().is_some() && !app.chat.working());
        let thread = window.rt.state.open.unwrap();
        test(&mut window, project, thread);
    });
}

fn links(app: &App, thread: ThreadId) -> Vec<(LinkKey, String)> {
    let links = app.state.threads[&thread].links.iter();
    let title = |it: &LinkedItem| match it {
        LinkedItem::Pull(it) => it.title.clone(),
        LinkedItem::Issue(it) => it.title.clone(),
    };
    links.map(|it| (it.key(), title(&it.item))).collect()
}

#[test]
fn an_issue_is_linked_to_a_thread_and_seen_in_both() {
    with_thread(|window, project, thread| {
        let key = LinkKey { project, issue: true, number: 7 };
        window.rt.update(|app, _| app.show_issues());
        window.rt.update(|app, _| {
            let (of, asked) = app.asked_issues().into_iter().find(|it| it.0 == project).expect("it is asked");
            let found = IssuesFound { issues: vec![issue("Crash on start")], more: false };
            app.hear(News::Issues(of, asked, Ok(found)));
            app.view_issue(project, 7);
        });
        window.settle();
        // On the page the user chooses a thread.
        window.click("/crumbs/link");
        window.settle();
        window.click(&format!("/entries/{thread}"));
        window.until(|app| app.is_linked(thread, key));
        assert_eq!(links(&window.rt.state, thread), [(key, "Crash on start".to_owned())]);
        window.settle();
        assert!(there(window, "/crumbs/linked-from"));

        // Whoever looks at it again keeps what it is called now.
        window.rt.update(|app, _| {
            let detail =
                IssueDetail { issue: Some(Box::new(issue("Crash at once"))), ..IssueDetail::default() };
            app.hear(News::IssueDetail(project, 7, Ok(detail)));
        });
        window.until(|app| links(app, thread)[0].1 == "Crash at once");

        // Beside the chat the same button takes the link away.
        window.rt.update(|app, _| {
            app.go_to(thread);
            app.visit_issue(project, 7);
        });
        window.settle();
        window.click("/crumbs/link");
        window.until(|app| links(app, thread).is_empty());
    });
}

#[test]
fn a_pull_request_is_linked_by_its_number() {
    with_thread(|window, project, thread| {
        window.rt.update(|app, tx| app.ask_for_link(tx));
        window.settle();
        let texts = texts();
        window.press(Key::Text("seven".into()));
        window.settle();
        assert!(window.shows(texts.link_pull_form));
        window.command('a');
        window.press(Key::Text("#7".into()));
        window.settle();
        assert!(!window.shows(texts.link_pull_form));
        // There is no server that could know one.
        window.click("/buttons/act");
        window.wait("why not", |window| there(window, "/wrong"));
        assert!(links(&window.rt.state, thread).is_empty());

        let pull = Pull { number: 7, title: "Faster start".into(), ..Pull::default() };
        window.rt.update(|app, _| {
            app.show_pulls();
            let (_, asked) =
                app.asked_pulls().into_iter().find(|it| it.0 == project).expect("it is asked for");
            app.hear(News::Pulls(project, asked, Ok(PullsFound { pulls: vec![pull], more: false })));
            app.go_to(thread);
        });
        window.settle();
        window.click("/buttons/act");
        let key = LinkKey { project, issue: false, number: 7 };
        window.until(|app| links(app, thread) == [(key, "Faster start".to_owned())]);
        assert!(window.rt.state.links.linking.is_none());
    });
}

#[test]
fn the_palette_links_the_open_thread_and_shows_what_it_is_linked_to() {
    let mut window = shown("harbor-links");
    window.rt.update(|app, _| app.close_beside());
    window.settle();
    let choose = |window: &mut Window, name: &str| {
        window.command('k');
        window.settle();
        window.press(Key::Text(name.into()));
        window.settle();
        window.press(Key::Enter);
        window.settle();
    };
    choose(&mut window, texts().show_linked_items);
    assert!(window.rt.state.beside() && window.rt.state.panel.shown == Tab::Links);
    choose(&mut window, texts().link_pull_to_thread);
    assert!(window.rt.state.links.linking.is_some());

    // Without a link there is nothing to show.
    let mut window = shown("harbor-links-none");
    window.rt.update(|app, _| app.close_beside());
    choose(&mut window, texts().show_linked_items);
    assert!(!window.rt.state.beside());
}

#[test]
fn the_row_of_a_thread_shows_its_issues_and_opens_them() {
    let mut window = shown("harbor-links");
    let thread = window.rt.state.open.unwrap();
    window.rt.update(|app, _| app.close_beside());
    window.settle();
    let badge = format!("/{thread}/about/issues");
    let label = |window: &Window| {
        let found = window.rt.elements().into_iter().find(|it| !it.exiting && it.path.ends_with(&badge));
        found.and_then(|it| it.label).unwrap_or_default()
    };
    assert!(label(&window).contains("#44") && label(&window).ends_with(texts().pulls_open));
    // Several are counted.
    window.rt.update(|app, _| {
        let thread = app.state.threads.get_mut(&thread).unwrap();
        let mut other = thread.links.iter().find(|it| it.key().issue).unwrap().clone();
        let LinkedItem::Issue(issue) = &mut other.item else { unreachable!() };
        (issue.number, issue.closed) = (45, true);
        thread.links.push(other);
        app.open = None;
    });
    window.settle();
    assert_eq!(label(&window), format!("{}: 2", texts().linked_issues));
    window.click(&badge);
    window.settle();
    assert_eq!(window.rt.state.open, Some(thread));
    assert!(window.rt.state.beside() && window.rt.state.panel.shown == Tab::Links);
}

#[test]
fn the_menu_of_an_address_in_the_chat_links_the_thread() {
    let mut window = shown("harbor-links");
    let of = |address: &str| crucible_kit::Link::Web(address.to_owned());
    let host = "https://github.harbor.test/harbor-notes/harbor";
    let mut offer = |address: String, key: &str| {
        window.rt.update(|app, _| app.offer_link(of(&address), rune::PointerPress { x: 700.0, y: 300.0 }));
        window.settle();
        let elements = window.rt.elements();
        let shown = elements.iter().any(|it| it.path.contains("link-menu") && it.path.ends_with(key));
        window.rt.update(|app, _| app.link_menu = None);
        window.settle();
        shown
    };
    // The issue is linked already, another pull request is not, and a page is neither.
    assert!(offer(format!("{host}/issues/44"), "/unlink"));
    assert!(offer(format!("{host}/pull/41"), "/link"));
    assert!(!offer("https://example.com/pull".into(), "/link"));
}

#[test]
fn one_that_nobody_looked_at_is_linked_once_it_is_known() {
    with_thread(|window, project, thread| {
        let key = LinkKey { project, issue: true, number: 7 };
        window.rt.update(|app, _| {
            app.link_unseen(thread, key);
            assert!(!app.is_linked(thread, key));
            let detail =
                IssueDetail { issue: Some(Box::new(issue("Crash on start"))), ..IssueDetail::default() };
            app.hear(News::IssueDetail(project, 7, Ok(detail)));
        });
        window.until(|app| links(app, thread) == [(key, "Crash on start".to_owned())]);
        // The user hears why one cannot be.
        let other = LinkKey { number: 8, ..key };
        window.rt.update(|app, _| app.link_unseen(thread, other));
        window.until(|app| app.problem.is_some());
        assert!(!window.rt.state.is_linked(thread, other));
    });
}

#[test]
fn a_pull_request_is_only_that_of_the_thread_that_opened_it() {
    let mut window = shown("harbor");
    window.rt.update(|app, _| {
        let project = app.state.projects.values().find(|it| it.name == "harbor").unwrap().id;
        let mut ours = app.state.threads.values_mut().filter(|it| it.project == Some(project));
        let (one, other) = (ours.next().unwrap(), ours.next().unwrap());
        for it in [&mut *one, &mut *other] {
            (it.branch, it.state) = (None, ThreadState::Active);
            it.workdir = "/srv/shared".into();
            it.links.clear();
        }
        let (one, other) = (one.id, other.id);
        let pull = |number| Pull { number, ..Pull::default() };
        app.list.pulls.insert(one, pull(7));
        app.list.pulls.insert(other, pull(7));
        let of = |app: &App, id| app.branch_pull(&app.state.threads[&id]).map(|it| it.number);
        assert_eq!((of(app, one), of(app, other)), (None, None), "nobody knows whose it is");

        let item = |number| LinkedItem::Pull(Box::new(pull(number)));
        let link = |number| crucible_proto::Linked { project, item: item(number), at: 0 };
        app.state.threads.get_mut(&one).unwrap().links = vec![link(7)];
        app.state.threads.get_mut(&other).unwrap().links = vec![link(8), link(9)];
        assert_eq!((of(app, one), of(app, other)), (Some(7), None));
        assert_eq!(app.pull_of(&app.state.threads[&other]).map(|it| it.number), Some(9));

        // In a folder of its own there is nobody else.
        app.state.threads.get_mut(&other).unwrap().workdir = "/srv/own".into();
        assert_eq!(of(app, other), Some(7));
    });
}

#[test]
fn the_number_that_is_copied_is_the_one_in_front_of_the_user() {
    let works = |window: &Window| Shortcut::CopyNumber.works(&window.rt.state);
    let mut window = Window::new(|app| *app = scene("harbor-links"));
    window.settle();
    window.rt.update(|app, _| {
        let pull = Pull { number: 41, ..Pull::default() };
        app.pull = app.open.map(|it| (it, pull));
    });
    assert!(works(&window));
    window.rt.update(|app, _| app.page = Some(Page::Threads));
    assert!(!works(&window), "the settings cover the thread");
    window.rt.update(|app, _| {
        app.page = None;
        app.board = Some(Board::Issues);
        app.issues.viewing = app.project().map(|it| (it, 7));
    });
    assert!(works(&window));
    let clipboard = rune::clipboard::memory();
    window.rt.use_clipboard(&clipboard);
    window.rt.update(|app, tx| {
        Shortcut::CopyNumber.run(app, tx);
    });
    assert_eq!(clipboard.text().unwrap().as_str(), "#7");
}
