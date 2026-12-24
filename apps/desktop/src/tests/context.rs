//! What stands below the field of a thread that has begun.

use super::{Window, scene};
#[test]
fn where_a_thread_works_stays_below_the_field() {
    let mut window = Window::new(|app| *app = scene("harbor-working"));
    let thread = window.rt.state.thread().unwrap().clone();
    let folder = thread.workdir.rsplit(['/', '\\']).next().unwrap().to_owned();
    // The sign of the folder and the name of the branch are enough.
    assert!(!window.shows(&folder) && window.names(&folder));
    assert!(window.shows(thread.branch.as_deref().unwrap()));
    // It works already, so there is nothing to choose.
    window.click("/around/where/workspace");
    window.settle();
    assert!(!window.rt.state.folders);
}
