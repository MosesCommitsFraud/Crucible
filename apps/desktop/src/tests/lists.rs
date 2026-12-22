//! The pull requests and the issues of a project as tabs beside a chat.

use super::*;
use crate::link::{IssuesFound, PullsFound};
use crate::way::Board;

fn shown(name: &'static str) -> Window {
    let mut window = Window::sized((1440.0, 900.0), move |app| *app = scene(name));
    window.settle();
    window
}

fn count(window: &Window, end: &str) -> usize {
    window.rt.elements().iter().filter(|it| !it.exiting && it.path.ends_with(end)).count()
}

/// The titles in the list, from above.
fn titles(window: &Window) -> Vec<String> {
    let all = window.rt.elements().into_iter();
    let titles = all.filter(|it| !it.exiting && it.path.ends_with("/first/title"));
    titles.filter_map(|it| it.text).collect()
}

fn pull(number: u64, title: &str, state: PullState) -> Pull {
    let url = format!("https://github.harbor.test/harbor-notes/harbor/pull/{number}");
    Pull { number, title: title.into(), url, state, ..Pull::default() }
}

#[test]
fn an_empty_panel_offers_what_belongs_to_the_project() {
    let mut window = shown("harbor-pull-tab");
    let project = window.rt.state.project().unwrap();
    window.rt.update(|app, _| app.drop_tabs(&[Tab::Pull(project, 41)]));
    window.rt.update(|app, tx| {
        app.toggle_beside();
        tx.blur();
    });
    window.settle();
    window.press(Key::Text("p".into()));
    assert_eq!(window.rt.state.panel.shown, Tab::Pull(project, 41), "that of the branch");

    // A thread without one cannot open it, but the lists.
    let mut window = shown("harbor-panel");
    window.click("/surfaces/pull");
    window.settle();
    assert_eq!(window.rt.state.panel.shown, Tab::New);
    window.click("/surfaces/issues");
    window.settle();
    assert_eq!(window.rt.state.panel.shown, Tab::Issues);
}

#[test]
fn a_line_of_the_list_opens_as_a_tab_of_its_own() {
    let mut window = shown("harbor-pulls-tab");
    let project = window.rt.state.project().unwrap();
    assert!(titles(&window).iter().any(|it| it == "Dark mode for the notes editor"), "{:?}", titles(&window));
    assert!(titles(&window).iter().all(|it| it != "Upgrade to Node 24"), "it is of another project");
    window.click(&format!("/pull-{project}-42"));
    window.settle();
    let app = &window.rt.state;
    assert!(app.board.is_none() && app.open.is_some());
    assert_eq!((app.panel.shown, app.pulls.viewing), (Tab::Pull(project, 42), Some((project, 42))));
    // Going back to the other tab shows that one again.
    window.rt.update(|app, tx| app.show_tab(Tab::Pull(project, 41), tx));
    assert_eq!(window.rt.state.pulls.viewing, Some((project, 41)));

    let mut window = shown("harbor-issues-tab");
    window.click(&format!("/issue-{project}-43", project = window.rt.state.project().unwrap()));
    window.settle();
    let project = window.rt.state.project().unwrap();
    assert_eq!(window.rt.state.panel.shown, Tab::Issue(project, 43));
    assert_eq!(window.rt.state.issues.viewing, Some((project, 43)));
}

#[test]
fn the_list_beside_a_chat_has_a_search_and_a_state_of_its_own() {
    let mut window = shown("harbor-pulls-tab");
    let project = window.rt.state.project().unwrap();
    window.click("/pulls-beside-states-trigger");
    window.settle();
    window.click_entry(texts().pulls_merged);
    assert!(titles(&window).is_empty());
    let known = |window: &mut Window, pulls: Vec<Pull>, more: bool| {
        window.rt.update(|app, _| {
            for asked in app.asked_pulls_beside() {
                let found = PullsFound { pulls: pulls.clone(), more };
                app.hear(News::Pulls(project, asked, Ok(found)));
            }
        });
        window.settle();
    };
    known(&mut window, vec![pull(9, "Sort the notes", PullState::Merged)], true);
    assert_eq!(titles(&window), ["Sort the notes"]);
    let app = &window.rt.state;
    assert_eq!(app.pull_list.wanted, Default::default(), "the page of all projects stays as it was");

    window.click("/further/more");
    window.settle();
    assert_eq!(window.rt.state.lists.pulls.more, 1);
    assert!(window.rt.state.asked_pulls_beside().iter().all(|it| it.most == 100));

    window.click("/pulls-beside/tools/search");
    window.press(Key::Text("zzz".into()));
    window.settle();
    known(&mut window, Vec::new(), false);
    assert!(titles(&window).is_empty() && window.shows(texts().no_issue_matches));

    // It is there again when the user comes back to the thread.
    let thread = window.rt.state.open.unwrap();
    let other = *window.rt.state.state.threads.keys().find(|it| **it != thread).unwrap();
    window.rt.update(|app, _| app.go_to(other));
    assert!(window.rt.state.lists.pulls.wanted.words.is_empty());
    window.rt.update(|app, _| app.go_to(thread));
    assert_eq!(window.rt.state.lists.pulls.wanted.words, "zzz");
}

#[test]
fn a_list_beside_a_chat_says_what_went_wrong() {
    let mut window = shown("harbor-issues-tab");
    window.click("/issues-beside-states-trigger");
    window.settle();
    window.click_entry(texts().issues_closed);
    window.rt.update(|app, _| {
        let (of, asked) = app.asked_issues_beside().unwrap();
        app.hear(News::Issues(of, asked, Err(Reason::NoForgeLogin.into())));
    });
    window.settle();
    assert!(window.shows(texts().issues_unavailable));
    window.click("/retry");
    window.rt.update(|app, _| {
        let (of, asked) = app.asked_issues_beside().unwrap();
        app.hear(News::Issues(of, asked, Ok(IssuesFound::default())));
    });
    window.settle();
    assert!(window.shows(texts().no_issues_filtered) && !window.shows(texts().issues_unavailable));
}

#[test]
fn a_chat_gets_what_an_agent_is_to_do_with_the_pull_request_beside_it() {
    let mut window = shown("harbor-pull-tab");
    let thread = window.rt.state.open;
    assert_eq!(count(&window, "/pull-places-trigger"), 0, "it works on that branch already");
    window.rt.update(|app, _| *app.draft_mut() = rune::TextEdit::new("Look:"));
    window.click("/to-chat");
    window.settle();
    let app = &window.rt.state;
    assert_eq!((app.open, app.board), (thread, None::<Board>));
    let draft = &app.draft().text;
    assert!(draft.starts_with("Look:\n\n") && draft.contains("> sam-okafor: "), "{draft}");

    let mut window = shown("harbor-issue-tab");
    let thread = window.rt.state.open;
    window.click("/crumbs/work");
    window.settle();
    let app = &window.rt.state;
    let draft = &app.draft().text;
    assert_eq!(app.open, thread);
    assert!(draft.starts_with("Issue #44: ") && !draft.contains("Work on this"), "{draft}");
}

#[test]
fn an_issue_can_be_made_beside_a_chat_for_its_project() {
    let mut window = shown("harbor-issues-tab");
    let project = window.rt.state.project().unwrap();
    window.click("/issues-beside/tools/new");
    window.settle();
    assert_eq!(window.rt.state.issue_targets(), [project]);
    window.rt.update(|app, _| {
        app.issues.creating.as_mut().unwrap().busy = true;
        let of = app.issues_of(project);
        app.issue_created(&of, Ok(50));
    });
    window.settle();
    assert_eq!(window.rt.state.panel.shown, Tab::Issue(project, 50));
}

#[test]
fn a_link_to_an_issue_of_a_project_opens_it_here() {
    let mut window = shown("harbor-issue-tab");
    let project = window.rt.state.project().unwrap();
    let address = "https://github.harbor.test/harbor-notes/harbor/issues/43#issuecomment-1";
    window.rt.update(|app, tx| app.follow_address(address.into(), tx));
    assert_eq!(window.rt.state.panel.shown, Tab::Issue(project, 43));
}
