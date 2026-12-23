//! Computers, models, projects, issues and pull requests behind their signs.

use crucible_proto::{Issue, IssueQuery, Pull, PullQuery, machines_in, models_in};
use rune::Key;

use super::{Window, scene};
use crate::app::App;
use crate::field::chips;
use crate::link::{IssuesAsked, IssuesFound, PullsAsked, PullsFound};

fn chosen(word: &str) -> String {
    chosen_after(word, |_| ())
}

/// What the first offer for a word writes, after a change to the app.
fn chosen_after(word: &str, change: fn(&mut App)) -> String {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor-names"));
    window.settle();
    window.rt.update(|app, _| {
        change(app);
        *app.draft_mut() = rune::TextEdit::new("");
    });
    window.settle();
    window.click("/line/text/input");
    for letter in word.chars() {
        window.press(Key::Text(letter.to_string()));
    }
    window.settle();
    window.press(Key::Enter);
    window.settle();
    chips::source(window.rt.state.draft())
}

#[test]
fn a_computer_a_model_and_a_project_are_named_by_a_word_of_theirs() {
    let machine = chosen("@hetz");
    assert_eq!(machines_in(&machine)[0].1.id, "hetzner", "{machine}");
    let model = chosen("@opus");
    let named = &models_in(&model)[0].1;
    assert!(named.account == "claude" && named.model.contains("opus") && model.ends_with(") "), "{model}");
    let project = chosen("@harbor-api");
    assert!(project.starts_with('@') && project.ends_with("harbor-api/ "), "{project}");
}

#[test]
fn a_computer_that_agents_may_not_use_is_not_offered() {
    let written = chosen_after("@hetz", |app| {
        app.hosts.known.values_mut().flatten().for_each(|it| it.machine.agents = Default::default());
    });
    assert!(machines_in(&written).is_empty(), "{written}");
}

/// The project has one pull request and two issues, the first of which may have a key of another service.
fn hear(app: &mut App, key: &str) {
    let project = app.thread().and_then(|it| it.project).expect("it has one");
    let issue = |number, title: &str, key: &str| Issue {
        number,
        title: title.into(),
        key: key.into(),
        url: format!("https://example.com/{number}"),
        ..Issue::default()
    };
    let pull = Pull { number: 12, title: "Sync queue".into(), ..Pull::default() };
    let found = PullsFound { pulls: vec![pull], ..PullsFound::default() };
    app.namable_pulls(project, &PullsAsked { query: PullQuery::open(), most: 50 }, &Ok(found));
    let issues = vec![issue(3, "Queue loses edits", key), issue(21, "Sync twice", "")];
    let found = IssuesFound { issues, more: false };
    let asked = IssuesAsked { query: IssueQuery::open(), most: 50 };
    app.namable_issues(&app.issues_of(project), &asked, &Ok(found));
}

#[test]
fn issues_and_pull_requests_are_named_with_the_same_sign() {
    let first = |word| chosen_after(word, |app| hear(app, ""));
    // The one that is called like that comes first, and else the pull requests do.
    assert_eq!(first("#21"), "#21 ");
    assert_eq!(first("#sync"), "#12 ");
    assert_eq!(first("#loses"), "#3 ");
    assert_eq!(first("@loses"), "#3 ");
    // One of another service goes with its address.
    assert_eq!(chosen_after("#eng-3", |app| hear(app, "ENG-3")), "[ENG-3](https://example.com/3) ");
}
