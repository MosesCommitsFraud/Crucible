//! What stands below the field of a thread that has begun.

use super::{Window, scene};
#[test]
fn where_a_thread_works_stays_below_the_field_if_the_user_wants() {
    let mut window = Window::new(|app| *app = scene("harbor-context"));
    let thread = window.rt.state.thread().unwrap().clone();
    let folder = thread.workdir.rsplit(['/', '\\']).next().unwrap().to_owned();
    assert!(window.shows(&folder));
    assert!(window.shows(thread.branch.as_deref().unwrap()));
    // It works already, so there is nothing to choose.
    window.click("/around/where/workspace");
    window.settle();
    assert!(!window.rt.state.folders);

    window.rt.update(|app, _| app.settings.keeps_context = false);
    window.settle();
    assert!(!window.shows(&folder));
}
