//! One pull request beside the list of them.

use super::*;
use crate::desk::{Field, On};
use crate::pull_page::approve::Approval;
use crate::pulls::{PullTab, Start};

const NODE: &str = "Upgrade to Node 24";
const COMMIT: &str = "1b0c665";

pub fn shown(name: &str) -> Window {
    let mut window = Window::sized((1280.0, 820.0), |app| *app = scene(name));
    window.settle();
    window
}

pub fn viewed(window: &Window) -> (ProjectId, u64) {
    window.rt.state.pulls.viewing.expect("one is in sight")
}

pub fn count(window: &Window, end: &str) -> usize {
    window.rt.elements().iter().filter(|it| !it.exiting && it.path.ends_with(end)).count()
}

fn no_login() -> Failure {
    Reason::NoForgeLogin.into()
}

#[test]
fn a_pull_request_opens_beside_the_list_and_shows_what_is_known_of_it() {
    let texts = texts();
    let mut window = shown("harbor-pulls-page");
    window.press_on(NODE, |it| it.path.ends_with("/first/title") && it.text.as_deref() == Some(NODE));
    window.settle();
    let (project, number) = viewed(&window);
    assert_eq!(number, 17);
    // What the list knows is there at once, and the list stays.
    assert!(count(&window, "/pull-page/head") == 1 && count(&window, "/first/title") == 4);
    let said = |body: &str| Ok(PullDetail { body: body.into(), ..PullDetail::default() });
    window.rt.update(|app, _| app.pull_detail_known(project, 41, said("about another one")));
    window.settle();
    assert!(!window.shows("about another one"));
    window.rt.update(|app, _| app.pull_detail_known(project, 17, said("why it is so")));
    window.settle();
    assert!(window.shows("why it is so") && window.shows(texts.no_comments));
    // What could not be read again does not take away what is there.
    window.rt.update(|app, _| app.pull_detail_known(project, 17, Err(no_login())));
    window.settle();
    assert!(window.shows("why it is so") && window.rt.state.problem.take().is_some());

    window.click("/strip/size");
    window.settle();
    assert!(window.rt.state.pulls.desk.large && count(&window, "/first/title") == 0);
    window.click("/strip/away");
    window.settle();
    assert!(window.rt.state.pulls.viewing.is_none() && count(&window, "/first/title") == 4);
}

#[test]
fn a_pull_request_that_cannot_be_read_is_asked_for_again() {
    let texts = texts();
    let mut window = shown("harbor-pull-failed");
    assert_eq!(count(&window, "/unavailable"), 1);
    window.click_text(texts.retry);
    window.settle();
    assert!(window.rt.state.pulls.detail.is_none() && count(&window, "/unavailable") == 0);
}

#[test]
fn the_changes_of_a_pull_request_come_when_its_code_is_looked_at() {
    let mut window = shown("harbor-pull");
    let (project, number) = viewed(&window);
    window.click("/pull-tab-2");
    window.settle();
    assert_eq!(window.rt.state.pulls.tab, PullTab::Code);
    let changes = || Changes { patch: crate::demo::CHANGES.into(), ..Changes::default() };
    window.rt.update(|app, _| app.pull_diff_known(project, 41, None, Ok(changes())));
    assert!(window.rt.state.pulls.files.totals().is_none());
    window.rt.update(|app, _| app.pull_diff_known(project, number, None, Ok(changes())));
    window.settle();
    let all = window.rt.state.pulls.files.totals().unwrap();
    // One commit is looked at apart, without taking away the changes of all of them.
    window.click("/pull-scope-trigger");
    window.settle();
    window.click_text(COMMIT);
    window.settle();
    let commit = window.rt.state.pulls.commit.clone().unwrap();
    window.rt.update(|app, _| app.pull_diff_known(project, number, Some("another"), Err(no_login())));
    assert!(window.rt.state.pulls.files_failed.is_none());
    window.rt.update(|app, _| app.pull_diff_known(project, number, Some(&commit), Ok(changes())));
    window.settle();
    let app = &window.rt.state;
    assert_eq!((app.pulls.files.totals(), app.pulls.commit_files.totals()), (Some(all), Some(all)));
}

#[test]
fn a_file_of_a_pull_request_is_marked_as_viewed() {
    let mut window = shown("harbor-pull-code");
    let texts = texts();
    let of = |seen: &str| texts.viewed_of.replacen("{}", seen, 1).replacen("{}", "1", 1);
    assert!(window.shows(&of("0")) && window.shows("24"));
    window.press_on("viewed", |it| it.role == "checkbox" && it.label.as_deref() == Some(texts.viewed));
    window.settle();
    assert!(window.shows(&of("1")));
    // It is folded then.
    assert!(!window.rt.elements().iter().any(|it| it.text.as_deref() == Some("24")));
}

#[test]
fn the_head_of_a_pull_request_copies_its_branch_and_what_checks_it_out() {
    let clipboard = rune::clipboard::memory();
    let mut window = shown("harbor-pull");
    window.rt.use_clipboard(&clipboard);
    window.click("/facts/branches/head");
    assert_eq!(clipboard.text().unwrap().as_str(), "chore/node-24");
    window.click("/pull-more-trigger");
    window.settle();
    window.click_text(texts().copy_checkout);
    window.settle();
    assert_eq!(clipboard.text().unwrap().as_str(), "gh pr checkout 17");
    window.click("/pull-more-trigger");
    window.settle();
    window.click_text(texts().copy_pull_number);
    assert_eq!(clipboard.text().unwrap().as_str(), "#17");
}

#[test]
fn a_review_of_a_pull_request_is_written_beside_its_changes() {
    let texts = texts();
    let mut window = shown("harbor-pull-code");
    window.click("/pull-composer-trigger");
    window.settle();
    window.click("/composer-mode-1");
    window.settle();
    // With nothing said only an approval can be sent.
    assert!(window.shows(texts.review_send) && !window.rt.state.can_send_review());
    window.click("/pull-verdict-trigger");
    window.settle();
    let approve = |it: &ElementInfo| it.text.as_deref() == Some(texts.review_approve);
    window.press_on("the choice", |it| approve(it) && !it.path.contains("/acts/"));
    window.settle();
    assert!(window.rt.state.pulls.verdict == Verdict::Approve && window.rt.state.can_send_review());
    window.rt.update(|app, _| {
        app.pulls.verdict = Verdict::Comment;
        app.pulls.files.set_comments(vec![crate::demo::remark_on_line()]);
    });
    window.settle();
    assert!(window.rt.state.can_send_review());
    assert!(window.shows(&texts.review_of.replacen("{}", "1", 1)));
    // Without a link to the daemon nothing goes out.
    window.click("/review/acts/ends/send");
    window.settle();
    assert!(window.rt.state.pulls.sent.is_none());
    let (project, number) = viewed(&window);
    window.rt.update(|app, _| app.reviewed(project, 41, Ok(())));
    assert!(window.rt.state.pulls.composing);
    window.rt.update(|app, _| app.reviewed(project, number, Err(no_login())));
    window.settle();
    assert_eq!(window.rt.state.pulls.files.comments().len(), 1);
    assert!(window.rt.state.problem.is_some());
    window.rt.update(|app, _| {
        app.pulls.sent = Some((app.pulls.files.comments(), String::new()));
        app.reviewed(project, number, Ok(()));
    });
    window.settle();
    assert!(!window.rt.state.pulls.composing && window.rt.state.pulls.files.comments().is_empty());
}

#[test]
fn nobody_decides_about_their_own_pull_request() {
    let mut window = shown("harbor-pull-comment");
    window.click("/pull-composer-trigger");
    window.settle();
    assert!(window.shows(texts().review_own) && count(&window, "/pull-verdict-trigger") == 0);
}

#[test]
fn a_comment_is_written_and_may_close_the_pull_request() {
    let texts = texts();
    let mut window = shown("harbor-pull");
    window.click("/pull-comment-field");
    window.settle();
    window.press(Key::Text("Not needed any more.".into()));
    window.settle();
    assert_eq!(window.rt.state.pulls.comment.text, "Not needed any more.");
    window.click("/comment/acts/ending");
    window.settle();
    assert!(window.shows(texts.close_sure));
    // What the daemon did with it is shown before the forge is asked again.
    let (project, number) = viewed(&window);
    let act = PullAct::Close { body: "Not needed any more.".into() };
    window.rt.update(|app, _| app.pull_acted(project, number, &act, Err(no_login())));
    assert_eq!(window.rt.state.pulls.comment.text, "Not needed any more.");
    window.rt.update(|app, _| app.pull_acted(project, number, &act, Ok(())));
    window.settle();
    let app = &window.rt.state;
    assert!(app.pulls.comment.text.is_empty() && !app.pulls.composing);
    assert_eq!(app.viewed_pull().unwrap().state, PullState::Closed);
    assert!(window.shows(texts.stands_closed) && count(&window, "/pull-places-trigger") == 0);
}

#[test]
fn discussions_on_lines_are_answered_and_settled_on_the_page_of_a_pull_request() {
    let mut window = shown("harbor-pull-talks");
    let asks = |window: &Window| {
        let known = window.rt.state.pulls.known().unwrap();
        known.discussions.iter().map(|it| it.id.clone()).collect::<Vec<_>>()
    };
    assert_eq!(asks(&window), ["d1", "d2"]);
    assert!(window.shows("This one still says") && window.shows("Good catch"));
    window.press_on("answer", |it| it.path.ends_with("/to-answer"));
    window.settle();
    assert_eq!(window.rt.state.pulls.answering[0].0, "d1");
    window.press(Key::Text("Moved.".into()));
    window.settle();
    assert_eq!(window.rt.state.pulls.answering[0].1.text, "Moved.");
    let (project, number) = viewed(&window);
    let act = Discussing::Answer("Moved.".into());
    window.rt.update(|app, _| app.discussed(project, number, "d1", &act, Err(no_login())));
    window.settle();
    // The answer stays to be sent again.
    assert!(window.rt.state.problem.is_some() && window.rt.state.pulls.answering.len() == 1);
    window.rt.update(|app, _| app.discussed(project, number, "d1", &act, Ok(())));
    window.settle();
    assert!(window.rt.state.pulls.answering.is_empty() && window.rt.state.pulls.discussing.is_none());
}

#[test]
fn what_is_settled_is_left_out_of_the_comments_if_the_user_likes_that() {
    let texts = texts();
    let mut window = shown("harbor-pull-talks");
    assert!(!window.shows(&(texts.hidden)(1)));
    window.click("/pull-comments-trigger");
    window.settle();
    window.click_text(texts.settled_comments);
    window.settle();
    assert!(window.rt.state.pulls.no_settled && window.shows(&(texts.hidden)(1)));
    // The next one is shown the same way.
    let (project, _) = viewed(&window);
    window.rt.update(|app, _| app.view_pull(project, 12));
    assert!(window.rt.state.pulls.no_settled);
}

#[test]
fn reviewers_assignees_labels_and_the_milestone_are_chosen_on_the_page_of_a_pull_request() {
    let texts = texts();
    let mut window = shown("harbor-pull-labels");
    assert!(window.shows(texts.facet_reviewers) && window.shows("good first issue"));
    assert!(!window.shows(texts.facet_milestone));
    for _ in 0..2 {
        window.click("/choose-Labels-trigger");
        window.settle();
    }
    window.press(Key::Text("goo".into()));
    window.settle();
    // Those that do not fit are gone, besides the one that it has.
    assert_eq!((count(&window, "/facet-0/name"), count(&window, "/facet-1/name")), (1, 0));
    // Nothing goes out without a link to the daemon, so nothing waits.
    window.press(Key::Enter);
    window.settle();
    assert!(!window.rt.state.pulls.editing);
    let (project, number) = viewed(&window);
    window.rt.update(|app, _| app.pulls.editing = true);
    window.rt.update(|app, _| app.pull_edited(project, number, Err(no_login())));
    assert!(!window.rt.state.pulls.editing && window.rt.state.problem.take().is_some());
    // One that is not set is chosen from the menu, and stands on the page meanwhile.
    window.rt.update(|app, _| app.choose_facet(On::Pull, PullFacet::Milestone));
    window.settle();
    assert!(window.shows(texts.facet_milestone));
}

#[test]
fn a_pull_request_of_somebody_else_is_approved_from_its_head() {
    let texts = texts();
    let mut window = shown("harbor-pull");
    assert!(window.shows(texts.review_approve) && window.shows(texts.review_refused));
    window.click("/acts/approve");
    window.settle();
    assert!(window.shows(texts.approve_sure) && window.rt.state.pulls.approval == Approval::None);
    // The second half of a double click answers nothing.
    window.click("/acts/approve");
    window.settle();
    assert!(window.shows(texts.approve_sure) && window.rt.state.pulls.approval == Approval::None);

    // It is said until the pull request was read again, which knows of the review.
    let (project, number) = viewed(&window);
    window.rt.update(|app, _| {
        app.pulls.approval = Approval::Sending;
        app.reviewed(project, number, Ok(()));
    });
    window.settle();
    assert!(window.shows(texts.you_approved));
    let detail = window.rt.state.pulls.known().unwrap().clone();
    let own = |at| Remark {
        author: detail.me.clone(),
        at,
        review: Some(Reviewed::Approved),
        reviews: true,
        ..Remark::default()
    };
    let newest = detail.commits[0].at;
    let mut known = |at| {
        let mut detail = detail.clone();
        detail.remarks.push(own(at));
        window.rt.update(|app, _| app.pull_detail_known(project, number, Ok(detail)));
        window.settle();
        window.shows(texts.you_approved)
    };
    assert!(known(newest + 1));
    assert!(!known(newest - 1), "it was before the newest commit");

    // What was begun is finished where it is written.
    window.rt.update(|app, _| app.pulls.summary = TextEdit::new("Nice"));
    window.settle();
    window.click("/acts/approve");
    window.settle();
    assert!(window.rt.state.pulls.composing && window.rt.state.pulls.reviews);

    // Nobody approves of their own.
    assert_eq!(count(&shown("harbor-pull-page"), "/acts/approve"), 0);
}

#[test]
fn a_commit_that_is_as_old_as_its_pull_request_comes_after_it() {
    // The words to the reviews need some room.
    let mut window = Window::sized((1800.0, 820.0), |app| *app = scene("harbor-pull-timeline"));
    window.rt.state.settings.language = Language::English;
    window.settle();
    let top = |part: &str| {
        let elements = window.rt.elements();
        let found = elements.iter().find(|it| it.path.contains(part));
        found.map(|it| it.rect[1]).unwrap_or_else(|| panic!("no {part}"))
    };
    assert!(top("/commit-") < top("/opened"), "the newest is first");
    assert!(window.shows("Changes requested"));
}

#[test]
fn a_pull_request_is_merged_by_a_second_press() {
    let texts = texts();
    let mut window = shown("harbor-pull");
    window.click("/acts/first");
    window.settle();
    assert!(window.shows(texts.merge_sure) && window.rt.state.pulls.merging.is_none());
    let (project, number) = viewed(&window);
    let act = MergeAct::Merge { how: Merging::Squash, delete: false };
    window.rt.update(|app, _| app.pulls.merging = Some(act));
    window.rt.update(|app, _| app.merged_on_page(project, number, act, Err(no_login())));
    assert!(window.rt.state.pulls.merging.is_none() && window.rt.state.problem.take().is_some());
    window.rt.update(|app, _| app.merged_on_page(project, number, act, Ok(())));
    window.settle();
    assert!(window.shows(texts.pulls_merged) && count(&window, "/acts/first") == 0);
    // Its branch is all that is left to do away with.
    window.click("/pull-more-trigger");
    window.settle();
    assert!(window.shows(texts.delete_branch) && !window.shows(texts.close_pull));
}

#[test]
fn what_comes_next_depends_on_how_the_pull_request_stands() {
    let texts = texts();
    let mut window = shown("harbor-pull");
    let mut first = |change: fn(&mut MergeBox, &mut Vec<Check>)| {
        window.rt.update(|app, _| {
            let Some(Ok(detail)) = &mut app.pulls.detail else { panic!("it is there") };
            let merge = detail.merge.as_mut().expect("it is open");
            **merge = MergeBox { ways: vec![Merging::Squash], ..MergeBox::default() };
            change(merge, &mut detail.checks);
        });
        window.settle();
        let elements = window.rt.elements();
        let words =
            elements.iter().filter(|it| it.path.contains("/acts/first")).find_map(|it| it.text.clone());
        words.unwrap_or_default()
    };
    assert_eq!(first(|it, _| it.state = MergeState::Conflicts), texts.resolve_conflicts);
    assert_eq!(first(|it, _| it.can_auto = true), texts.merge_auto);
    assert_eq!(first(|it, _| it.auto = Some(Merging::Rebase)), texts.merge_waits);
    assert_eq!(first(|it, _| it.queued = true), texts.merge_is_queued);
    let passed = |it: &mut MergeBox, checks: &mut Vec<Check>| {
        it.can_auto = true;
        checks.iter_mut().for_each(|it| it.state = CheckState::Passed);
    };
    assert_eq!(first(passed), texts.merge);
    assert_eq!(first(|it, _| (it.state, it.can_update) = (MergeState::Behind, true)), texts.merge);
    window.click("/pull-behind-trigger");
    window.settle();
    assert!(window.shows(texts.update_branch));
}

#[test]
fn the_log_of_a_failed_check_is_shown_and_handed_to_an_agent() {
    let texts = texts();
    let mut window = shown("harbor-pull-log");
    // Only where it failed, with the numbers of its lines.
    assert!(window.shows("error TS2322") && !window.shows("Current runner version"));
    assert!(window.shows("src/server.ts:41"));
    window.rt.update(|app, _| app.log_known("https://other", Ok("not this".into())));
    window.settle();
    assert!(!window.shows("not this"));
    window.click_text(texts.show_whole_log);
    window.settle();
    assert!(window.shows("Current runner version"));
    // One of its own that did not fail says so, without a log to hand over.
    window.click("/check-1");
    window.settle();
    assert!(window.rt.state.pulls.check.as_deref() == Some("test") && count(&window, "/acts/fix") == 0);

    // The thread that is on its branch already gets it, to be sent by the user.
    let mut window = shown("harbor-pull-log");
    let there = window.rt.state.thread_on("chore/node-24").unwrap();
    window.click("/check/acts/fix");
    window.settle();
    assert_eq!(window.rt.state.open, Some(there));
    let draft = window.rt.state.draft().text.clone();
    assert!(draft.contains("typecheck") && draft.contains("#17"), "{draft}");
    assert!(draft.contains("Process completed with exit code 2."), "{draft}");
}

#[test]
fn a_thread_works_on_the_branch_of_a_pull_request_once_it_is_here() {
    let mut window = shown("harbor-pull");
    let (project, number) = viewed(&window);
    let start = |window: &mut Window, start| {
        window.rt.update(|app, _| app.pulls.starting = Some((start, "Look at this.".into())));
    };
    start(&mut window, Start::Work);
    window.rt.update(|app, _| app.pull_taken(project, number, Err(no_login())));
    assert!(window.rt.state.beside_list().is_some() && window.rt.state.problem.take().is_some());
    start(&mut window, Start::Work);
    let taken = crate::link::News::PullTaken(project, number, Ok("chore/node-24".into()));
    window.rt.update(|app, tx| app.hear_in(taken, tx));
    window.settle();
    // What is written goes into its field.
    window.press(Key::Text("!".into()));
    let app = &window.rt.state;
    assert!(app.beside_list().is_none() && app.open.is_none() && app.apart);
    assert_eq!(app.on_branch.as_deref(), Some("chore/node-24"));
    assert_eq!(app.draft().text.replace('!', ""), "Look at this.");
    assert!(app.draft().text.contains('!'));
    // The branch belongs to that draft alone.
    window.rt.update(|app, _| app.new_thread(Some(project)));
    assert!(window.rt.state.on_branch.is_none());
}

#[test]
fn who_went_on_meanwhile_is_not_brought_back_to_the_pull_request() {
    let mut window = shown("harbor-pull");
    let (project, number) = viewed(&window);
    let thread = *window.rt.state.state.threads.keys().next().unwrap();
    window.rt.update(|app, _| app.pulls.starting = Some((Start::Work, String::new())));
    window.rt.update(|app, _| app.go_to(thread));
    window.rt.update(|app, _| app.pull_taken(project, number, Ok("chore/node-24".into())));
    assert_eq!((window.rt.state.open, &window.rt.state.on_branch), (Some(thread), &None));
}

#[test]
fn the_name_and_the_description_are_written_anew() {
    let texts = texts();
    let mut window = shown("harbor-pull-editing");
    let (project, number) = viewed(&window);
    window.click_text(texts.markdown_preview);
    window.settle();
    assert!(window.rt.state.pulls.desk.writing[0].preview && window.shows("Runs 200 times"));
    window.rt.update(|app, _| *app.pulls.desk.words(&Field::Body) = rune::TextEdit::new(""));
    // A description may be empty, a name may not.
    assert!(window.rt.state.can_save(On::Pull, &Field::Body));
    window.rt.update(|app, _| app.pulls.desk.write(Field::Title, ""));
    assert!(!window.rt.state.can_save(On::Pull, &Field::Title));
    let title = "Wait for the checkout";
    window.rt.update(|app, _| *app.pulls.desk.words(&Field::Title) = rune::TextEdit::new(title));
    let act = PullAct::Rename { title: title.into() };
    window.rt.update(|app, _| app.pull_acted(project, number, &act, Ok(())));
    window.settle();
    // The list knows it as well.
    assert!(window.rt.state.pulls.desk.written(&Field::Title).is_none());
    assert!(count(&window, "/first/title") > 0 && window.shows("Wait for the checkout"));
    assert!(!window.shows("Remove the sleep from the checkout test"));
}

#[test]
fn new_commits_are_said_before_a_merge_of_older_ones() {
    let texts = texts();
    let mut window = shown("harbor-pull-moved");
    assert!(window.shows("5eadbee"));
    window.click_text(texts.load_commits);
    window.settle();
    assert!(!window.shows("5eadbee"));
}

#[test]
fn a_task_in_the_description_is_ticked() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        let project = window.rt.state.project().unwrap();
        let known = |edit| {
            let url = "https://github.com/a/b/pull/7".into();
            let pull = Pull { number: 7, title: "Tasks".into(), url, ..Pull::default() };
            let body = "\nCloses #37 and #4\n\n- [ ] Tests for #5\n- [ ] Notes\n".into();
            let can = PullCan { edit, ..PullCan::default() };
            Ok(PullDetail { pull: Some(Box::new(pull)), body, can, ..PullDetail::default() })
        };
        window.rt.update(|app, _| {
            app.go_to_pull(project, 7);
            app.pull_detail_known(project, 7, known(false));
        });
        window.settle();
        let boxes = |window: &Window| {
            let all = window.rt.elements().into_iter();
            all.filter(|it| !it.exiting && it.role == "checkbox" && it.focusable).collect::<Vec<_>>()
        };
        assert!(boxes(&window).is_empty(), "only who may change it can");
        window.rt.update(|app, _| app.pull_detail_known(project, 7, known(true)));
        window.settle();
        let [x, y, width, height] = boxes(&window)[1].rect;
        window.press_at(x + width / 2.0, y + height / 2.0);
        let body = "\nCloses #37 and #4\n\n- [ ] Tests for #5\n- [x] Notes\n".into();
        assert_eq!(window.rt.state.pulls.acting, Some(PullAct::Describe { body }));
    });
}

#[test]
fn lines_that_differ_only_in_spaces_are_hidden_as_the_user_likes_it() {
    let mut window = shown("harbor-pull");
    assert!(window.rt.state.settings.hides_space);
    let (project, number) = viewed(&window);
    window.click("/pull-tab-2");
    let patch = "diff --git a/f b/f\n--- a/f\n+++ b/f\n@@ -1,2 +1,2 @@\n-a\n-b\n+  a\n+c\n";
    let changes = || Ok(Changes { patch: patch.into(), ..Changes::default() });
    window.rt.update(|app, _| app.pull_diff_known(project, number, None, changes()));
    window.settle();
    assert_eq!(window.rt.state.pulls.files.totals(), Some((1, 1)));
    // One of its commits is shown in the same way.
    window.rt.update(|app, _| app.show_pull_commit(Some("1b0c665".into())));
    window.rt.update(|app, _| app.pull_diff_known(project, number, Some("1b0c665"), changes()));
    assert_eq!(window.rt.state.pulls.commit_files.totals(), Some((1, 1)));
    window.settle();
    window.press_on("show", |it| it.label.as_deref() == Some(texts().show_space));
    let app = &window.rt.state;
    assert_eq!((app.pulls.files.totals(), app.pulls.commit_files.totals()), (Some((2, 2)), Some((2, 2))));
}

#[test]
fn what_was_put_beside_a_pull_request_is_read_a_page_at_a_time() {
    let texts = texts();
    let mut window = shown("harbor-pull-artifacts");
    assert!(window.shows("Bundle size") && window.shows("@harbor-ci") && window.shows(COMMIT));
    assert!(!window.shows("<h1>Coverage</h1>"), "one is open at a time");
    window.click("/artifact-2/head");
    window.settle();
    assert_eq!(window.rt.state.pulls.artifacts.open, Some(2));
    assert_eq!((count(&window, "/said/html/source"), count(&window, "/artifact-1/open")), (1, 0));
    window.click("/artifact-2/head");
    window.settle();
    assert_eq!(window.rt.state.pulls.artifacts.open, None);

    window.click("/pages/next");
    window.settle();
    let head = window.rt.state.viewed_pull().unwrap().head.clone();
    let pull = viewed(&window);
    let last = PullArtifacts { all: Vec::new(), more: false };
    let known = |window: &mut Window, page, found: Result<PullArtifacts, Failure>| {
        window.rt.update(|app, _| app.pull_artifacts_known(pull, &(head.clone(), page), found));
        window.settle();
    };
    known(&mut window, 1, Ok(last.clone()));
    assert!(window.rt.state.pulls.artifacts.known.is_none(), "it left that page");
    known(&mut window, 2, Err(no_login()));
    assert!(window.shows(texts.retry));
    known(&mut window, 2, Ok(last.clone()));
    assert_eq!(count(&window, "/artifacts/empty"), 0, "only the first page can say so");
    window.click("/pages/before");
    known(&mut window, 1, Ok(last));
    assert_eq!(count(&window, "/artifacts/empty"), 1);

    // Elsewhere there are none, and no tab for them.
    assert!(!shown("harbor-pull").shows(texts.pull_artifacts));
}

#[test]
fn what_belongs_to_a_pull_request_stands_at_its_right_once_there_is_room() {
    let texts = texts();
    let mut window = shown("harbor-pull-busy");
    // Beside the list there is no room for it, so it stands above what was said.
    assert_eq!((count(&window, "/sides/rail"), count(&window, "/about/reviewers")), (0, 1));
    window.click("/strip/size");
    window.settle();
    assert_eq!((count(&window, "/sides/rail"), count(&window, "/about/reviewers")), (1, 0));
    assert!(window.shows(texts.waits_on_your_review) && window.shows(texts.up_to_date));
    assert!(window.shows(texts.kind_tests) && window.shows("area:payments"));
    // It stays where it is while the talk beside it scrolls.
    let top = |window: &Window| window.rect("the rail", |it| it.path.ends_with("/rail/reviewers"))[1];
    let head = |window: &Window| window.rect("the tabs", |it| it.path.ends_with("/pull-page/tabs"))[1];
    let before = top(&window) - head(&window);
    window.rt.wheel(600.0, 500.0, -600.0);
    window.settle();
    assert!((top(&window) - head(&window) - before).abs() < 0.5);
    window.press_on("the checks", |it| {
        it.path.ends_with("/rail/changes/checks") || it.path.ends_with("/checks") && it.role == "button"
    });
    window.settle();
    assert_eq!(window.rt.state.pulls.tab, PullTab::Checks);
    assert_eq!(count(&window, "/sides/rail"), 0);
}

#[test]
fn what_failed_is_named_at_the_right_and_the_branch_is_brought_up_to_date() {
    let texts = texts();
    let mut window = shown("harbor-pull-busy-failing");
    assert!(window.shows(texts.trouble_failing));
    let failed = |window: &Window| {
        window
            .rt
            .elements()
            .iter()
            .filter(|it| it.path.contains("/failed-") && it.path.ends_with("/show"))
            .count()
    };
    assert_eq!(failed(&window), 2);
    window.click("/pull-behind-trigger");
    window.settle();
    assert!(window.shows(texts.update_branch));
}

#[test]
fn what_happened_stands_between_the_comments() {
    let texts = texts();
    let mut window = shown("harbor-pull-busy-large");
    assert!(window.shows(texts.opened_this) && window.shows(&(texts.commits_added)(2)));
    let tops = |window: &Window| {
        let elements = window.rt.elements();
        let of = |part: &str| elements.iter().find(|it| it.path.ends_with(part)).map(|it| it.rect[1]);
        (of("/list/opened"), of("/list/card-c1"))
    };
    let (opened, first) = tops(&window);
    assert!(opened.unwrap() < first.unwrap(), "the oldest is first");
    window.click("/comments/head/order");
    window.settle();
    window.rt.wheel(600.0, 500.0, -3_000.0);
    window.settle();
    let (opened, first) = tops(&window);
    assert!(opened.unwrap() > first.unwrap());
}
