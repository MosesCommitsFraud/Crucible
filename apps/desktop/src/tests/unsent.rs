//! New threads that were begun and not sent.

use rune::Key;

use super::{Window, scene, texts};
use crate::app::App;
use crate::attach::plain;
use crate::overview;

fn begin() -> Window {
    let mut window = Window::sized((1280.0, 1200.0), |app| *app = scene("harbor"));
    window.settle();
    window
}

/// Begins one in the project with that name.
fn write(window: &mut Window, project: &str, text: &str) {
    let app = &window.rt.state;
    let project = app.state.projects.values().find(|it| it.name == project).unwrap().id;
    window.rt.update(|app, tx| {
        app.new_thread(Some(project));
        app.write(tx);
    });
    window.settle();
    window.press(Key::Text(text.into()));
    window.settle();
}

fn listed(app: &App) -> Vec<String> {
    app.listed_unsent().iter().map(|it| it.said(texts())).collect()
}

/// Each later than the one before.
fn tick(window: &mut Window) {
    use std::sync::atomic::{AtomicU64, Ordering};
    // Later than any clock a scene starts with.
    static NOW: AtomicU64 = AtomicU64::new(4_000_000_000_000);
    window.rt.state.clock = || NOW.fetch_add(1, Ordering::Relaxed);
}

#[test]
fn what_was_begun_has_a_row_and_goes_on_where_it_was() {
    let mut window = begin();
    tick(&mut window);
    let known = window.rt.state.open.unwrap();
    let names: Vec<_> =
        overview::projects(&window.rt.state).iter().map(|it| it.name.clone()).take(2).collect();
    write(&mut window, &names[0], "Add a test\nand run it");
    assert!(listed(&window.rt.state).is_empty(), "what is new has no row while it is written");
    window.rt.state.apart = true;
    window.rt.state.wished = true;

    // Another new one leaves it alone.
    write(&mut window, &names[1], "Fix the build");
    assert_eq!(listed(&window.rt.state), ["Add a test"]);
    window.rt.update(|app, _| app.open(known));
    window.settle();
    assert_eq!(listed(&window.rt.state), ["Fix the build", "Add a test"]);
    assert!(window.shows("Fix the build") && window.shows(&names[1]));

    window.click_text("Add a test");
    window.settle();
    let app = &window.rt.state;
    let project = app.project().and_then(|it| app.state.projects.get(&it)).unwrap();
    assert_eq!((app.written_text().as_str(), &project.name), ("Add a test\nand run it", &names[0]));
    assert!(app.apart && app.wished, "what was chosen for it is chosen still");
    // Its row stays as it was, whatever is written now.
    window.press(Key::Text(" again".into()));
    window.settle();
    assert_eq!(listed(&window.rt.state), ["Fix the build", "Add a test"]);

    // The numbers and the keys for the next one count them, too.
    window.rt.update(|app, tx| app.open_numbered(0, tx));
    window.settle();
    assert_eq!(window.rt.state.written_text(), "Fix the build");
    window.rt.update(|app, tx| app.step_thread(true, tx));
    window.settle();
    assert_eq!(window.rt.state.written_text(), "Add a test\nand run it again");
    // And so does the way back.
    window.rt.update(|app, _| app.go_to_last());
    window.settle();
    assert_eq!(window.rt.state.written_text(), "Fix the build");

    // Whoever empties one does not want it any more.
    window.rt.update(|app, _| {
        app.rewrite("");
        app.open(known);
    });
    assert_eq!(listed(&window.rt.state), ["Add a test"]);
}

#[test]
fn what_was_begun_is_discarded_and_comes_back() {
    let mut window = begin();
    let known = window.rt.state.open.unwrap();
    let project = overview::projects(&window.rt.state)[0].name.clone();
    write(&mut window, &project, "Add a test");
    window.rt.update(|app, _| app.open(known));
    window.settle();
    let id = window.rt.state.listed_unsent()[0].id;
    window.click_secondary(&format!("/unsent/{id}/card"));
    window.settle();
    window.click("/rows/discard");
    window.settle();
    assert!(window.rt.state.listed_unsent().is_empty());
    assert_eq!(window.rt.state.open, Some(known));
    window.rt.update(|app, _| app.undo());
    assert_eq!(listed(&window.rt.state), ["Add a test"]);

    // The same while it is written, with what was added since.
    window.rt.update(|app, _| app.open_unsent(id));
    window.rt.update(|app, _| app.rewrite("Add two tests"));
    window.rt.update(|app, _| app.discard_unsent(id));
    assert_eq!((window.rt.state.open, window.rt.state.written_text().as_str()), (None, ""));
    window.rt.update(|app, _| app.undo());
    assert!(window.rt.state.is_writing(id));
    assert_eq!(window.rt.state.written_text(), "Add two tests");
}

#[test]
fn a_thread_says_that_something_in_it_was_not_sent() {
    let mut window = begin();
    let known = window.rt.state.open.unwrap();
    window.rt.update(|app, _| app.rewrite("and the docs"));
    let other = overview::listed(&window.rt.state).iter().map(|it| it.id).find(|it| *it != known).unwrap();
    window.settle();
    let says = |window: &Window| {
        let said = texts().unsent_draft;
        window.rt.elements().iter().any(|it| it.label.as_deref() == Some(said))
    };
    assert!(!says(&window), "its field shows it");
    window.rt.update(|app, _| app.open(other));
    window.settle();
    assert!(says(&window));
    window.rt.update(|app, _| app.discard_draft_of(known));
    window.settle();
    assert!(!says(&window));
    window.rt.update(|app, _| app.undo());
    assert_eq!(window.rt.state.draft_of(Some(known)).as_deref(), Some("and the docs"));
}

#[test]
fn what_was_begun_is_there_after_a_restart() {
    let folder = tempfile::tempdir().unwrap();
    let mut window = begin();
    tick(&mut window);
    window.rt.state.remember(folder.path()).unwrap();
    let names: Vec<_> =
        overview::projects(&window.rt.state).iter().map(|it| it.name.clone()).take(2).collect();
    write(&mut window, &names[0], "Add a test");
    write(&mut window, &names[1], "Fix the build");
    let file = plain(std::path::Path::new("docs/plan.pdf"));
    window.rt.state.add(None, file.clone());
    window.rt.update(|app, _| app.save());

    let mut later = App::new();
    later.remember(folder.path()).unwrap();
    assert_eq!((later.written_text().as_str(), later.attached()), ("Fix the build", [file].as_slice()));
    assert_eq!(listed(&later), ["Fix the build", "Add a test"]);
    assert_eq!(later.project, window.rt.state.project);
    // What did not change is not written again.
    assert_eq!(later.kept().unsent, window.rt.state.kept().unsent);
}

#[test]
fn an_image_that_comes_after_its_draft_was_discarded_is_there_once_it_is_back() {
    let mut window = begin();
    let project = overview::projects(&window.rt.state)[0].name.clone();
    write(&mut window, &project, "Look at this");
    let (name, id) = (window.rt.state.attach_as(), window.rt.state.writing_id());
    window.rt.state.attached.entry(None).or_default().pending = 2;
    let file = plain(std::path::Path::new("shot.png"));
    window.rt.update(|app, _| {
        app.discard_unsent(id);
        app.taken(name, Ok(file.clone()));
        app.undo();
    });
    let app = &window.rt.state;
    assert!(app.is_writing(id) && app.attaching());
    assert_eq!(app.attached(), std::slice::from_ref(&file));
    let other = plain(std::path::Path::new("other.png"));
    window.rt.update(|app, _| app.taken(name, Ok(other)));
    let app = &window.rt.state;
    assert!(!app.attaching() && app.attached().len() == 2);
}

/// The daemon may take an image long after its draft was left.
#[test]
fn an_image_finds_the_draft_it_was_for() {
    let mut window = begin();
    let known = window.rt.state.open.unwrap();
    let project = overview::projects(&window.rt.state)[0].name.clone();
    write(&mut window, &project, "Look at this");
    let name = window.rt.state.attach_as();
    window.rt.state.attached.entry(None).or_default().pending = 1;
    window.rt.update(|app, _| app.open(known));
    let file = plain(std::path::Path::new("shot.png"));
    window.rt.update(|app, _| app.taken(name, Ok(file.clone())));
    assert!(window.rt.state.attached().is_empty());
    let id = window.rt.state.listed_unsent()[0].id;
    window.rt.update(|app, _| app.open_unsent(id));
    assert_eq!(window.rt.state.attached(), [file]);
    assert!(!window.rt.state.attaching());
}
