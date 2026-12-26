//! What was begun on a pull request or an issue and is not saved yet.

use super::pull::{shown, viewed};
use super::*;
use crate::desk::{Desk, Field, On};

const TITLE: &str = "Wait for the checkout";

fn words(desk: &Desk, field: &Field) -> Option<String> {
    desk.written(field).map(|it| it.words.text.clone())
}

/// The name and the description of the pull request in sight, as they are being written anew.
fn both(window: &Window) -> (Option<String>, Option<String>) {
    let desk = &window.rt.state.pulls.desk;
    (words(desk, &Field::Title), words(desk, &Field::Body))
}

/// Begins both, with these words.
fn begin(window: &mut Window, title: Option<&str>, body: Option<&str>) {
    window.rt.update(|app, _| {
        let now = app.viewed_pull().unwrap().title.clone();
        app.pulls.desk.write(Field::Title, &now);
        let now = app.pulls.known().unwrap().body.clone();
        app.pulls.desk.write(Field::Body, &now);
        for (field, words) in [(Field::Title, title), (Field::Body, body)] {
            if let Some(words) = words {
                *app.pulls.desk.words(&field) = TextEdit::new(words);
            }
        }
    });
}

/// Writes down what was begun and reads it again, as the next start does.
fn start_again(app: &mut App) {
    let kept = serde_json::to_string(&app.all_begun()).unwrap();
    app.leave_pull();
    app.leave_issue();
    app.begun = serde_json::from_str(&kept).unwrap();
}

fn failure() -> Result<(), crucible_proto::Failure> {
    Err(Reason::NoForgeLogin.into())
}

#[test]
fn a_name_and_a_description_that_were_not_saved_are_there_again() {
    let mut window = shown("harbor-pull-page");
    let (project, number) = viewed(&window);
    let detail = window.rt.state.pulls.known().unwrap().clone();
    let title = window.rt.state.viewed_pull().unwrap().title.clone();
    // One after the other, and the first stays.
    for (pencil, more) in [("/head/about/title/edit", " again"), ("/description/head/edit", "More.")] {
        window.click(pencil);
        window.settle();
        window.press(Key::Text(more.into()));
        window.settle();
    }
    let begun = (Some(format!("{title} again")), Some(format!("{}More.", detail.body)));
    assert_eq!(both(&window), begun);
    // Another one has nothing of it.
    window.rt.update(|app, _| app.view_pull(project, number + 1));
    assert_eq!(both(&window), (None, None));
    window.rt.update(|app, _| app.view_pull(project, number));
    assert_eq!(both(&window), begun);
    // Nor is it lost with the next start.
    window.rt.update(|app, _| {
        start_again(app);
        app.view_pull(project, number);
        // Before it is known what stands there now, nothing can be replaced.
        app.pulls.detail = None;
        assert!(!app.can_save(On::Pull, &Field::Title));
        app.pull_detail_known(project, number, Ok(detail));
        assert!(app.can_save(On::Pull, &Field::Title));
    });
    window.settle();
    assert_eq!(both(&window), begun);
    assert!(!window.shows(texts().original_changed));
    // One is given up, and the other stays.
    window.click("/about/title/cancel");
    window.settle();
    assert_eq!(both(&window), (None, begun.1));
}

#[test]
fn a_field_in_which_nothing_was_changed_is_not_kept() {
    let mut window = shown("harbor-pull-page");
    // Lines may end in another way there.
    let said = window.rt.state.pulls.known().unwrap().body.replace('\n', "\r\n");
    begin(&mut window, None, Some(&format!("{said}\n")));
    assert_eq!(window.rt.state.all_begun(), []);
}

#[test]
fn a_change_of_the_original_is_said_and_can_be_seen_before_it_is_replaced() {
    let mut window = shown("harbor-pull-page");
    let (project, number) = viewed(&window);
    begin(&mut window, None, Some("Mine"));
    let mut detail = window.rt.state.pulls.known().unwrap().clone();
    detail.body = "Theirs".into();
    let pull = detail.pull.as_mut().unwrap();
    (pull.title, pull.updated) = (TITLE.into(), pull.updated + 1);
    window.rt.update(|app, _| app.pull_detail_known(project, number, Ok(detail)));
    window.settle();
    // The name was not touched, so it follows.
    assert_eq!(both(&window), (Some(TITLE.into()), Some("Mine".into())));
    let app = &window.rt.state;
    assert_eq!(app.changed_meanwhile(On::Pull, &Field::Title), None);
    assert_eq!(app.changed_meanwhile(On::Pull, &Field::Body), Some("Theirs"));
    // It is still said when the page was left and is back.
    window.rt.update(|app, _| {
        app.leave_pull();
        app.view_pull(project, number);
    });
    window.settle();
    assert!(window.shows(texts().original_changed) && !window.shows("Theirs"));
    window.click_text(texts().show_original);
    window.settle();
    assert!(window.shows("Theirs"));
    assert_eq!(both(&window), (None, Some("Mine".into())));
}

#[test]
fn only_what_was_saved_is_gone() {
    let mut window = shown("harbor-pull-page");
    let (project, number) = viewed(&window);
    begin(&mut window, Some(TITLE), Some("Mine"));
    let rename = PullAct::Rename { title: TITLE.into() };
    window.rt.update(|app, _| app.pull_acted(project, number, &rename, failure()));
    assert!(window.rt.state.problem.take().is_some());
    assert_eq!(both(&window), (Some(TITLE.into()), Some("Mine".into())));
    window.rt.update(|app, _| app.pull_acted(project, number, &rename, Ok(())));
    assert_eq!(both(&window), (None, Some("Mine".into())));
    // The same while its page is not in sight.
    let describe = PullAct::Describe { body: "Mine".into() };
    window.rt.update(|app, _| {
        app.leave_pull();
        app.pull_acted(project, number, &describe, failure());
        app.view_pull(project, number);
    });
    assert_eq!(both(&window), (None, Some("Mine".into())));
    window.rt.update(|app, _| {
        app.leave_pull();
        app.pull_acted(project, number, &describe, Ok(()));
        assert_eq!(app.all_begun(), []);
        app.view_pull(project, number);
    });
    assert_eq!(both(&window), (None, None));
}

#[test]
fn what_is_written_while_a_text_is_saved_stays() {
    let mut window = shown("harbor-pull-page");
    let (project, number) = viewed(&window);
    begin(&mut window, None, Some("Mine"));
    window.rt.update(|app, _| {
        app.pulls.desk.written_mut(&Field::Body).unwrap().saving = true;
        *app.pulls.desk.words(&Field::Body) = TextEdit::new("Mine, and more");
        app.pull_acted(project, number, &PullAct::Describe { body: "Mine".into() }, Ok(()));
    });
    assert_eq!(both(&window).1.as_deref(), Some("Mine, and more"));
    // It was the user who changed it.
    assert_eq!(window.rt.state.changed_meanwhile(On::Pull, &Field::Body), None);
}

#[test]
fn the_texts_of_an_issue_are_there_again_too() {
    let mut window = shown("harbor-issue");
    let (project, number) = window.rt.state.issues.viewing.unwrap();
    let known = window.rt.state.issues.known().unwrap().clone();
    window.click("/head/title/edit");
    window.settle();
    window.press(Key::Text(" twice".into()));
    window.settle();
    window.rt.update(|app, _| {
        app.issues.desk.write(Field::Body, &known.body);
        *app.issues.desk.words(&Field::Body) = TextEdit::new("Mine");
        start_again(app);
        app.view_issue(project, number);
        let known = IssueDetail { body: "Theirs".into(), ..known };
        app.issue_detail_known(project, number, Ok(known));
    });
    window.settle();
    let both = |window: &Window| {
        let desk = &window.rt.state.issues.desk;
        (words(desk, &Field::Title), words(desk, &Field::Body))
    };
    let (title, body) = both(&window);
    let title = title.unwrap();
    assert!(title.ends_with(" twice") && body.as_deref() == Some("Mine"));
    assert!(window.shows(texts().original_changed));
    window.rt.update(|app, _| {
        app.leave_issue();
        app.hear(News::IssueChanged(project, number, IssueAct::Rename { title }, Ok(())));
        app.view_issue(project, number);
    });
    assert_eq!(both(&window), (None, body));
}

#[test]
fn answers_are_begun_side_by_side_and_leave_one_by_one() {
    let mut window = shown("harbor-pull-answers");
    let (project, number) = viewed(&window);
    window.rt.update(|app, _| app.pulls.answering.clear());
    window.settle();
    for said in ["First.", "Second."] {
        window.press_on("answer", |it| it.path.ends_with("/to-answer"));
        window.settle();
        window.press(Key::Text(said.into()));
        window.settle();
    }
    let answers = |window: &Window| {
        let all = window.rt.state.pulls.answering.iter();
        all.map(|it| (it.0.clone(), it.1.text.clone())).collect::<Vec<_>>()
    };
    let begun = answers(&window);
    assert_eq!(begun.iter().map(|it| it.1.as_str()).collect::<Vec<_>>(), ["First.", "Second."]);
    assert_ne!(begun[0].0, begun[1].0);
    window.rt.update(|app, _| {
        start_again(app);
        app.view_pull(project, number);
    });
    assert_eq!(answers(&window), begun);
    // One that fails stays, and one that arrives leaves alone.
    let act = Discussing::Answer("First.".into());
    window.rt.update(|app, _| app.discussed(project, number, &begun[0].0, &act, failure()));
    assert_eq!(answers(&window), begun);
    window.rt.update(|app, _| app.discussed(project, number, &begun[0].0, &act, Ok(())));
    assert_eq!(answers(&window), begun[1..]);
}

#[test]
fn an_answer_that_an_earlier_version_kept_is_read() {
    let project = ProjectId::new();
    let read = |answering: serde_json::Value| {
        let begun = serde_json::json!({
            "project": project, "number": 7, "comment": "Hm", "answering": answering
        });
        let mut app = App::new();
        app.begun = serde_json::from_value(serde_json::json!([begun])).unwrap();
        app.view_pull(project, 7);
        assert_eq!(app.pulls.comment.text, "Hm");
        app.pulls.answering.iter().map(|it| (it.0.clone(), it.1.text.clone())).collect::<Vec<_>>()
    };
    assert_eq!(read(serde_json::json!(["d1", "Moved."])), [("d1".to_owned(), "Moved.".to_owned())]);
    assert_eq!(read(serde_json::Value::Null), []);
}
