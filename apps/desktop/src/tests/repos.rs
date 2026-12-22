//! What the user set for repositories, and how pull requests start.

use crucible_proto::{MergeWay, Merging, ProjectId};

use super::{Window, scene};
use crate::settings::Page;

#[test]
fn a_project_keeps_up_with_its_server_without_the_others() {
    let mut window = Window::sized((1280.0, 2400.0), |app| *app = scene("harbor"));
    window.rt.update(|app, _| app.show_page(Page::SourceControl));
    window.settle();
    let of = |window: &Window, project: Option<ProjectId>| window.rt.state.state.repos.of(project);
    assert_eq!(of(&window, None), (false, true, MergeWay::Last));
    window.click("/repos/rows/strip/choice");
    window.settle();
    assert_eq!(of(&window, None), (false, false, MergeWay::Last));

    let project = *window.rt.state.state.projects.keys().next().unwrap();
    window.rt.update(|app, _| app.show_scope(Some(project)));
    window.settle();
    window.click("/repos/rows/pull/choice");
    window.settle();
    assert_eq!((of(&window, Some(project)).0, of(&window, None).0), (true, false));
    window.click("/pull/about/named/signs/reset");
    window.settle();
    assert!(window.rt.state.state.repos.projects.is_empty());
}

#[test]
fn a_pull_request_starts_with_what_was_set_or_else_picked_last() {
    let mut window = Window::sized((1280.0, 2400.0), |app| *app = scene("harbor"));
    let project = *window.rt.state.state.projects.keys().next().unwrap();
    let usual = |window: &Window, project| window.rt.state.usual_merge(project);
    assert_eq!(usual(&window, Some(project)), None);
    window.rt.update(|app, _| app.last_merge = Some(Merging::Rebase));
    assert_eq!(usual(&window, Some(project)), Some(Merging::Rebase));
    window.rt.update(|app, _| {
        app.set_repos(|it| it.way = MergeWay::Merge);
        app.change_own_repos(project, |it| it.way = Some(MergeWay::Last));
    });
    assert_eq!(
        (usual(&window, None), usual(&window, Some(project))),
        (Some(Merging::Merge), Some(Merging::Rebase))
    );
    let kept = window.rt.state.kept();
    assert_eq!(kept.merging, Some(Merging::Rebase));
}
