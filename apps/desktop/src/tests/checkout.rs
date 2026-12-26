//! A pull request that is named among the branches, and brought here for a new thread.

use crucible_proto::{Failure, Reason};
use rune::{Key, Tx};

use super::{Window, scene, texts};
use crate::app::App;
use crate::choice::Of;
use crate::link::News;

/// The branch menu of a new thread, with these words in its search.
fn searched(words: &'static str) -> Window {
    let mut window = Window::new(|app| *app = scene("harbor-new"));
    window.settle();
    window.rt.update(|app, tx| app.offer(Of::Branches, tx));
    window.settle();
    window.press(Key::Text(words.into()));
    window.settle();
    window
}

fn taken(app: &mut App, result: Result<String, Failure>) {
    let project = app.project().expect("one is chosen");
    app.hear(News::PullTaken(project, 41, result));
}

#[test]
fn a_pull_request_is_offered_where_a_branch_is_searched() {
    let texts = texts();
    for words in ["#41", "gh pr checkout 41", "https://github.harbor.test/harbor-notes/harbor/pull/41"] {
        assert!(searched(words).shows(texts.checkout_pull), "{words}");
    }
    assert!(!searched("main").shows(texts.checkout_pull));
    // A thread that works already stays on its branch.
    let mut window = Window::new(|app| {
        *app = scene("harbor-work");
        app.offer(Of::Beside, &mut Tx::default());
        app.search_choices("#41");
    });
    window.settle();
    assert!(!window.shows(texts.checkout_pull));
}

#[test]
fn its_branch_comes_to_a_worktree_or_to_the_project() {
    for (button, apart) in [("/buttons/tree", true), ("/buttons/here", false)] {
        let mut window = searched("#41");
        window.rt.state.draft_mut().text = "look at this".into();
        window.press(Key::Enter);
        window.settle();
        assert!(window.shows(texts().checkout_resolves));
        window.rt.update(|app, _| crate::demo::pulls::tell(app, 41));
        window.settle();
        assert!(!window.shows(texts().checkout_resolves));
        window.click(button);
        window.settle();
        window.rt.update(|app, _| taken(app, Err(Reason::NoCommit.into())));
        window.settle();
        assert!(window.rt.state.checkout.is_some(), "why it failed is said there");
        window.click(button);
        window.rt.update(|app, _| taken(app, Ok("ci/cache".into())));
        window.settle();
        let app = &mut window.rt.state;
        assert!(app.checkout.is_none() && app.open.is_none());
        assert_eq!((app.apart, app.on_branch.as_deref()), (apart, apart.then_some("ci/cache")));
        assert_eq!(app.draft_mut().text, "look at this");
    }
}

#[test]
fn one_of_another_repository_is_not_taken_for_it() {
    let mut window = searched("https://github.harbor.test/else/where/pull/41");
    window.press(Key::Enter);
    window.settle();
    window.rt.update(|app, _| crate::demo::pulls::tell(app, 41));
    window.settle();
    let said = texts().checkout_elsewhere.replacen("{}", "github.harbor.test/else/where", 1);
    assert!(window.shows(&said));
    window.press(Key::Enter);
    window.settle();
    assert!(window.shows(&said) && window.rt.state.checkout.is_some());
}

#[test]
fn a_number_typed_while_the_branch_comes_does_not_lock_the_dialog() {
    let mut window = searched("#41");
    window.press(Key::Enter);
    window.settle();
    window.rt.update(|app, _| crate::demo::pulls::tell(app, 41));
    window.settle();
    window.click("/buttons/tree");
    window.settle();
    window.click("/checkout-reference");
    window.settle();
    window.command('a');
    window.press(Key::Text("#42".into()));
    window.rt.update(|app, tx| {
        app.keep_checkout(u64::MAX, tx);
        taken(app, Err(Reason::NoCommit.into()));
    });
    window.settle();
    window.click("/buttons/cancel");
    window.settle();
    assert!(window.rt.state.checkout.is_none());
}
