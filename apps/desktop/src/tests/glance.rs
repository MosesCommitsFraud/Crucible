//! What was used, below the field of a new thread and in the details of one.

use super::*;

fn window(name: &'static str) -> Window {
    let mut window = Window::sized(SIZE, |app| *app = scene(name));
    window.settle();
    window
}

fn label(window: &Window, end: &str) -> Option<String> {
    let elements = window.rt.elements();
    elements.iter().find(|it| !it.exiting && it.path.ends_with(end)).and_then(|it| it.label.clone())
}

#[test]
fn a_new_thread_shows_the_use_below_its_field() {
    let mut window = window("harbor-glance");
    let claude = label(&window, "/glance/row-0/course-claude").expect("the course of Claude");
    assert!(claude.contains("39") && claude.contains(texts().limits_left), "{claude}");
    assert!(label(&window, "/course-codex").is_some());
    assert!(label(&window, "/activity").is_some() && label(&window, "/by-agent").is_some());
    window.click("/course-claude");
    window.settle();
    assert_eq!(window.rt.state.page, Some(Page::Usage));
}

#[test]
fn it_can_be_hidden_and_is_not_there_without_numbers() {
    let mut window = window("harbor-glance");
    window.rt.update(|app, _| app.settings.glance = false);
    window.settle();
    assert!(label(&window, "/course-claude").is_none());
}

#[test]
fn the_details_show_the_course_of_their_agent_alone() {
    let window = window("harbor-glance-details");
    let provider = window.rt.state.account().unwrap().provider.clone();
    let elements = window.rt.elements();
    let courses = elements.iter().filter(|it| !it.exiting && it.path.ends_with("/course")).count();
    assert_eq!(courses, 1, "{provider}");
}

#[test]
fn it_is_added_up_anew_only_when_something_is_new() {
    let mut window = window("harbor-glance");
    let one = window.rt.state.glance();
    assert!(std::rc::Rc::ptr_eq(&one, &window.rt.state.glance()));
    window.rt.update(|app, _| _ = app.spending.shown.hidden.insert("codex".into()));
    let other = window.rt.state.glance();
    assert!(!std::rc::Rc::ptr_eq(&one, &other) && other.courses.len() == 1);
}
