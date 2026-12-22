//! The settings of a single project.

use rune::Key;

use super::{Window, with_daemon};
use crate::overview;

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
    });
}
