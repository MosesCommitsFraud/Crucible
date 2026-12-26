//! What stands beside the changes of a pull request, and what is done with it apart from merging it.

use super::pull::{count, shown, viewed};
use super::*;

#[test]
fn discussions_stand_below_their_lines_and_settled_ones_wait_behind_faces() {
    let mut window = shown("harbor-pull-talks-code");
    let card = |window: &Window, id: &str| count(window, &format!("/inline-{id}/around/card"));
    assert_eq!((card(&window, "d1"), card(&window, "d2")), (1, 0));
    // They stand on the line itself, whichever of them it has first.
    window.click("/inline-d1/over/faces");
    window.settle();
    assert_eq!((card(&window, "d1"), card(&window, "d2")), (1, 1));
    window.click("/inline-d1/over/faces");
    window.settle();
    assert_eq!((card(&window, "d1"), card(&window, "d2")), (1, 0));
    // One is answered where it stands.
    window.click("/inline-d1/around/card/rest/reply/to-answer");
    window.settle();
    window.press(Key::Text("Moved.".into()));
    window.settle();
    let answering = window.rt.state.pulls.answering.as_ref();
    assert_eq!(answering.map(|it| (it.0.as_str(), it.1.text.as_str())), Some(("d1", "Moved.")));
    // Folded, only its head is left.
    window.click("/inline-d1/around/card/head/turn");
    window.settle();
    assert_eq!(count(&window, "/inline-d1/around/card/rest"), 0);
}

#[test]
fn discussions_without_a_line_among_the_changes_stand_above_them() {
    let mut window = shown("harbor-pull-talks-code");
    assert!(window.shows(texts().talks_elsewhere));
    assert_eq!((count(&window, "/list/lost-d3"), count(&window, "/list/lost-d1")), (1, 0));
    window.click("/talks-elsewhere/turn");
    window.settle();
    assert_eq!(count(&window, "/list/lost-d3"), 0);
}

#[test]
fn a_branch_that_lags_says_by_how_much_and_is_brought_up_to_date_in_two_ways() {
    let mut window = shown("harbor-pull-behind");
    let texts = texts();
    assert!(window.shows(&(texts.merge_behind_by)(3).replacen("{base}", "main", 1)));
    assert_eq!((count(&window, "/ways/update"), count(&window, "/ways/update-by-rebase")), (1, 1));
    // Where the server cannot do it, nothing offers it.
    window.rt.update(|app, _| {
        let Some(Ok(detail)) = &mut app.pulls.detail else { panic!("it is there") };
        detail.merge.as_mut().expect("it is open").can_rebase = false;
    });
    window.settle();
    assert_eq!((count(&window, "/ways/update"), count(&window, "/ways/update-by-rebase")), (1, 0));
}

#[test]
fn waiting_runs_are_allowed_by_a_second_press() {
    let mut window = shown("harbor-pull-behind");
    window.rt.update(|app, _| app.pulls.behind = false);
    window.settle();
    assert!(window.shows(texts().allow_runs));
    window.click("/tabs/allow-runs");
    window.settle();
    assert!(window.shows(texts().allow_runs_sure) && window.rt.state.pulls.acting.is_none());
}

#[test]
fn a_merged_pull_request_can_be_taken_back() {
    let mut window = shown("harbor-pull");
    let (project, number) = viewed(&window);
    let act = MergeAct::Merge { how: Merging::Squash, delete: false };
    window.rt.update(|app, _| app.merged_on_page(project, number, act, Ok(())));
    window.settle();
    window.click("/pull-more-trigger");
    window.settle();
    window.click_text(texts().revert_pull);
    window.settle();
    assert!(window.shows(texts().revert_sure));
    window.rt.update(|app, _| app.pull_acted(project, number, &PullAct::Revert, Ok(())));
    window.settle();
    assert!(window.shows(texts().revert_opened));
}

#[test]
fn whether_maintainers_may_push_is_said_and_changed() {
    let mut window = shown("harbor-pull-foreign");
    assert!(window.shows(texts().maintainers_may));
    let (project, number) = viewed(&window);
    window.rt.update(|app, _| app.pull_acted(project, number, &PullAct::Maintainers { may: false }, Ok(())));
    assert_eq!(window.rt.state.pulls.known().map(|it| it.can.maintainers), Some(Some(false)));
}

#[test]
fn files_viewed_on_the_server_are_viewed_here_and_the_other_way_round() {
    let mut window = shown("harbor-pull-code");
    let path = ".node-version";
    let seen = |window: &Window| window.rt.state.pulls.files.viewed().len();
    let (project, number) = viewed(&window);
    let detail = |window: &Window| window.rt.state.pulls.known().unwrap().clone();
    let known = PullDetail { viewed: Some(vec![path.into()]), ..detail(&window) };
    window.rt.update(|app, _| app.pull_detail_known(project, number, Ok(known)));
    window.settle();
    assert_eq!(seen(&window), 1);
    // The server is told, and what it refuses is taken back.
    window.press_on("viewed", |it| it.role == "checkbox" && it.label.as_deref() == Some(texts().viewed));
    window.settle();
    assert_eq!((seen(&window), detail(&window).viewed), (0, Some(Vec::new())));
    window.rt.update(|app, _| app.pull_file_ticked(path, false, true));
    window.settle();
    assert_eq!((seen(&window), detail(&window).viewed), (1, Some(vec![path.into()])));
}

#[test]
fn a_review_that_was_not_sent_is_there_again() {
    let mut window = shown("harbor-pull-review");
    let (project, number) = viewed(&window);
    window.rt.update(|app, _| app.pulls.summary = TextEdit::new("Almost."));
    let comments = window.rt.state.pulls.files.comments();
    assert!(!comments.is_empty());
    window.rt.update(|app, _| app.view_pull(project, number + 1));
    assert!(window.rt.state.pulls.files.comments().is_empty());
    assert!(window.rt.state.pulls.summary.text.is_empty());
    // It is written down and read again as it was.
    let kept = serde_json::to_string(&window.rt.state.all_begun()).unwrap();
    window.rt.update(|app, _| {
        app.begun = serde_json::from_str(&kept).unwrap();
        app.view_pull(project, number);
    });
    assert_eq!(window.rt.state.pulls.files.comments(), comments);
    assert_eq!(window.rt.state.pulls.summary.text, "Almost.");
}

#[test]
fn lines_below_the_last_change_come_when_they_are_asked_for() {
    let path = ".node-version";
    let asked = |text: &str| {
        let mut window = shown("harbor-pull-code");
        window.click_text(texts().more_context);
        window.settle();
        window.rt.update(|app, _| {
            let head = app.seen_head().unwrap();
            app.hear(News::PullFile(head, path.into(), Ok(Some(text.into()))));
        });
        window.settle();
        window
    };
    let window = asked("24\nhydrogen\n");
    assert!(window.shows("hydrogen") && !window.shows(texts().more_context));
    // Lines of another state do not get in between, and it can be asked for again.
    let window = asked("26\nhydrogen\n");
    assert!(!window.shows("hydrogen"));
    assert!(window.shows(texts().more_context));
    assert_eq!(window.rt.state.toasts.entries().len(), 1);
}

#[test]
fn a_comment_and_an_answer_that_were_not_sent_are_there_again() {
    let mut window = shown("harbor-pull-talks");
    let (project, number) = viewed(&window);
    window.rt.update(|app, _| {
        app.pulls.comment = TextEdit::new("A long one.");
        app.pulls.answering = Some(("d1".into(), TextEdit::new("Moved.")));
        app.view_pull(project, number + 1);
        assert!(app.pulls.comment.text.is_empty() && app.pulls.answering.is_none());
        app.view_pull(project, number);
    });
    let pulls = &window.rt.state.pulls;
    let answering = pulls.answering.as_ref().map(|it| (it.0.as_str(), it.1.text.as_str()));
    assert_eq!((pulls.comment.text.as_str(), answering), ("A long one.", Some(("d1", "Moved."))));
    // What arrives while another one is in sight is not there any more, and what does not is said.
    let act = PullAct::Comment { body: "A long one.".into() };
    window.rt.update(|app, _| {
        app.leave_pull();
        app.pull_acted(project, number, &act, Err(Reason::NoForgeLogin.into()));
        assert!(app.problem.take().is_some());
        app.pull_acted(project, number, &act, Ok(()));
        app.view_pull(project, number);
    });
    assert!(window.rt.state.pulls.comment.text.is_empty() && window.rt.state.pulls.answering.is_some());
}

#[test]
fn what_is_written_while_something_is_sent_stays() {
    let mut window = shown("harbor-pull-review");
    let (project, number) = viewed(&window);
    let sent = window.rt.state.pulls.files.comments();
    let new = Comment { text: "One more".into(), ..sent[0].clone() };
    window.rt.update(|app, _| {
        app.pulls.summary = TextEdit::new("Almost.");
        app.pulls.sent = Some((sent.clone(), "Almost.".into()));
        app.pulls.files.set_comments(sent.iter().cloned().chain([new.clone()]).collect());
        app.pulls.summary = TextEdit::new("Almost. But");
        app.reviewed(project, number, Ok(()));
        app.pulls.comment = TextEdit::new("Thanks, and");
        app.pull_acted(project, number, &PullAct::Comment { body: "Thanks".into() }, Ok(()));
    });
    let pulls = &window.rt.state.pulls;
    assert_eq!(pulls.files.comments(), [new]);
    assert_eq!((pulls.summary.text.as_str(), pulls.comment.text.as_str()), ("Almost. But", "Thanks, and"));
}

#[test]
fn changes_that_could_not_be_read_do_not_hide_those_of_a_commit() {
    const COMMIT: &str = "1b0c665";
    let mut window = shown("harbor-pull-code");
    let (project, number) = viewed(&window);
    window.rt.update(|app, _| {
        let refused = || Err(Reason::NoForgeLogin.into());
        app.pull_diff_known(project, number, None, refused());
        assert!(app.pulls.failed().is_some());
        app.show_pull_commit(Some(COMMIT.into()));
        assert!(app.pulls.failed().is_none());
        // Back to all of them, that they are missing is still said.
        app.show_pull_commit(None);
        assert!(app.pulls.failed().is_some());
        app.show_pull_commit(Some(COMMIT.into()));
        app.pull_diff_known(project, number, None, refused());
        assert!(app.pulls.failed().is_none());
        app.pull_diff_known(project, number, Some(COMMIT), refused());
        app.pull_diff_known(project, number, None, Ok(Changes::default()));
        assert!(app.pulls.failed().is_some(), "the commit is still missing");
    });
}
