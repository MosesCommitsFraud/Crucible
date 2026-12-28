//! What others change in the folder of a thread.

use super::*;

#[test]
fn what_others_change_is_shown_without_coming_back_to_the_window() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        git(folder.path(), &["init", "--quiet", "--initial-branch", "main"]);
        for (name, value) in [("user.name", "Test"), ("user.email", "test@example.invalid")] {
            git(folder.path(), &["config", name, value]);
        }
        git(folder.path(), &["config", "commit.gpgsign", "false"]);
        std::fs::write(folder.path().join("idea"), "one\n").unwrap();
        git(folder.path(), &["add", "--all"]);
        git(folder.path(), &["commit", "--quiet", "--message", "first"]);
        let mut window = Window::in_project(profile, folder.path());
        window.send("say done");
        window.until(|app| app.thread().is_some_and(|it| app.state.active_turn(it.id).is_none()));
        window.rt.state.choose_changes(Source::Uncommitted);
        window.until(|app| app.review.totals() == Some((0, 0)));

        std::fs::write(folder.path().join("idea"), "one\ntwo\n").unwrap();
        window.until(|app| app.review.totals() == Some((1, 0)));
        // And once more, as the daemon is asked again.
        std::fs::write(folder.path().join("idea"), "one\ntwo\nthree\n").unwrap();
        window.until(|app| app.review.totals() == Some((2, 0)));
        git(folder.path(), &["commit", "--quiet", "--all", "--message", "second"]);
        window.until(|app| app.review.totals() == Some((0, 0)));
        assert_eq!(window.rt.state.problem, None);
    });
}
