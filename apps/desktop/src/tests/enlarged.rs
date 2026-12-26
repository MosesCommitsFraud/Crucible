//! Images over the whole window, and drawing on them.

use std::sync::Arc;

use crucible_proto::Attachment;
use rune::Key;

use super::{Window, scene, texts, with_daemon};
use crate::app::App;

/// Goes down at one place of an element, over another and up there. Both in parts of its size.
fn pull(window: &mut Window, path: &str, from: [f32; 2], to: [f32; 2]) {
    let [x, y, wide, high] = window.rect(path, |it| it.path.ends_with(path));
    let at = |[a, b]: [f32; 2]| (x + wide * a, y + high * b);
    let ((a, b), (c, d)) = (at(from), at(to));
    window.rt.pointer_down(a, b);
    window.rt.pointer_move((a + c) / 2.0, (b + d) / 2.0);
    window.rt.pointer_move(c, d);
    window.rt.pointer_up(c, d);
    window.settle();
}

fn image(folder: &std::path::Path, name: &str) -> Attachment {
    let path = folder.join(name);
    image::RgbaImage::from_pixel(400, 200, image::Rgba([20, 40, 200, 255])).save(&path).unwrap();
    Attachment { name: name.into(), path: path.to_string_lossy().into_owned(), image: true }
}

/// Shows it once it is loaded.
fn enlarge(app: &mut App, image: &Attachment) {
    app.pictures.start(Arc::new(|| {}));
    assert!(app.pictures.enlarged(&image.path).unwrap().wait().is_ok());
    app.enlarge(image.clone());
}

fn marks(window: &Window) -> usize {
    window
        .rt
        .state
        .enlarged
        .as_ref()
        .and_then(|it| it.drawing.as_ref())
        .map_or(0, crate::enlarged::Drawing::marks)
}

#[test]
fn an_image_comes_closer_and_the_others_of_the_message_follow() {
    let mut window = Window::new(|app| *app = scene("enlarged"));
    window.settle();
    let zoom = |window: &Window| window.rt.state.enlarged.as_ref().map(|it| it.zoom);
    assert_eq!(zoom(&window), Some(1.0));
    pull(&mut window, "/image", [0.5, 0.5], [0.5, 0.5]);
    assert_eq!(zoom(&window), Some(2.0));
    // Pulling moves it, and does not press.
    pull(&mut window, "/image", [0.5, 0.5], [0.3, 0.5]);
    assert_eq!(zoom(&window), Some(2.0));
    window.press(Key::Text("0".into()));
    window.settle();
    assert_eq!(zoom(&window), Some(1.0));
    window.click("/away");
    assert_eq!(zoom(&window), None);

    let folder = tempfile::tempdir().unwrap();
    let both = [image(folder.path(), "one.png"), image(folder.path(), "two.png")];
    window.rt.update(|app, _| {
        both.iter().for_each(|it| app.add(app.open, it.clone()));
        enlarge(app, &both[1]);
    });
    window.settle();
    assert!(window.shows("two.png (2/2)"));
    window.press(Key::Right);
    window.settle();
    assert!(window.shows("one.png (1/2)"));
}

#[test]
fn the_keys_lead_past_an_image_that_is_missing() {
    let folder = tempfile::tempdir().unwrap();
    let both = [image(folder.path(), "one.png"), image(folder.path(), "two.png")];
    std::fs::remove_file(folder.path().join("one.png")).unwrap();
    let mut window = Window::new(|app| *app = scene("harbor"));
    window.rt.update(|app, _| {
        both.iter().for_each(|it| app.add(app.open, it.clone()));
        app.pictures.start(Arc::new(|| {}));
        assert!(app.pictures.enlarged(&both[0].path).unwrap().wait().is_err());
        app.enlarge(both[0].clone());
    });
    window.settle();
    assert!(window.shows("one.png (1/2)"));
    window.press(Key::Right);
    window.settle();
    assert!(window.shows("two.png (2/2)"));
}

#[test]
fn what_is_drawn_can_be_undone_and_is_not_lost_by_accident() {
    let mut window = Window::new(|app| *app = scene("enlarged"));
    let folder = tempfile::tempdir().unwrap();
    let one = image(folder.path(), "one.png");
    window.rt.update(|app, _| {
        app.add(app.open, one.clone());
        app.add(app.open, image(folder.path(), "two.png"));
        enlarge(app, &one);
    });
    window.settle();
    window.click("/caption/draw-on-it");
    window.settle();
    assert!(window.shows(texts().status_done));
    pull(&mut window, "/drawing/ground", [0.2, 0.2], [0.6, 0.4]);
    window.press(Key::Text("a".into()));
    window.settle();
    pull(&mut window, "/drawing/ground", [0.2, 0.8], [0.6, 0.8]);
    assert_eq!(marks(&window), 2);
    // The next image waits.
    window.press(Key::Right);
    window.settle();
    assert!(window.shows("one.png (1/2)"));

    window.press(Key::Text("t".into()));
    window.settle();
    pull(&mut window, "/drawing/ground", [0.4, 0.1], [0.4, 0.1]);
    window.rt.paste("Here");
    window.settle();
    window.press(Key::Enter);
    window.settle();
    assert_eq!(marks(&window), 3);
    window.press(Key::Text("e".into()));
    window.settle();
    pull(&mut window, "/drawing/ground", [0.4, 0.8], [0.4, 0.8]);
    assert_eq!(marks(&window), 2);
    window.click("/line/undo");
    window.settle();
    assert_eq!(marks(&window), 3);

    window.press(Key::Escape);
    window.settle();
    assert!(window.rt.state.enlarged.as_ref().is_some_and(|it| it.drawing.is_none()));
    window.press(Key::Escape);
    window.settle();
    assert!(window.rt.state.enlarged.is_none());
}

#[test]
fn an_image_that_was_drawn_on_takes_the_place_of_the_other() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        window.new_thread();
        let one = image(folder.path(), "one.png");
        window.rt.update(|app, _| {
            app.add(app.open, one.clone());
            let (rgba, link) = (vec![255; 400 * 200 * 4], app.link.as_ref().unwrap());
            let layer = (400, 200, Arc::from(rgba));
            link.attach(app.open, crate::link::Given::Drawn { over: one.clone(), layer }, None, true);
        });
        window.until(|app| app.attached().iter().all(|it| it.path != one.path));
        let files = window.rt.state.attached().to_vec();
        assert_eq!((files.len(), files[0].name.as_str()), (1, "one.png"));
        let drawn = image::open(&files[0].path).unwrap().into_rgba8();
        assert_eq!(drawn.get_pixel(5, 5).0, [255; 4]);
    });
}

#[test]
fn an_image_in_an_answer_opens_and_has_a_menu() {
    let mut window = Window::new(|app| *app = scene("harbor-pictured"));
    window.settle();
    let label = texts().preview_named.replace("{}", "The checkout");
    let found = |it: &rune::ElementInfo| it.label.as_deref() == Some(&*label);
    let [x, y, wide, high] = window.rect("the image", found);
    assert!((wide / high - 1.6).abs() < 0.01 && wide <= 480.0, "{wide} x {high}");
    let clipboard = rune::clipboard::memory();
    window.rt.use_clipboard(&clipboard);
    window.rt.secondary_down(x + wide / 2.0, y + high / 2.0);
    window.rt.secondary_up(x + wide / 2.0, y + high / 2.0);
    window.settle();
    window.click_entry(texts().copy_whole_path);
    assert!(window.rt.state.picture_menu.is_none());

    window.press_on("the image", found);
    window.settle();
    let shown = window.rt.state.enlarged.as_ref().expect("it is shown").image();
    assert_eq!(clipboard.text().map(|it| it.to_string()), Some(shown.path.clone()));
}

#[test]
fn the_images_a_tool_gave_back_open() {
    let mut window = Window::new(|app| *app = scene("harbor-given"));
    window.settle();
    assert!(!window.shows(texts().no_output), "the images are what it gave back");
    let found = |it: &rune::ElementInfo| it.role == "button" && it.label.as_deref() == Some("image-1");
    let [_, _, wide, high] = window.rect("the image", found);
    assert!((wide / high - 1.6).abs() < 0.02, "{wide} x {high}");
    window.press_on("the image", found);
    window.settle();
    assert_eq!(window.rt.state.enlarged.as_ref().expect("it is shown").image().name, "image-1");
}

#[test]
fn a_box_on_an_image_goes_into_the_message_with_what_is_said() {
    let folder = tempfile::tempdir().unwrap();
    let one = image(folder.path(), "one.png");
    let mut window = Window::new(|app| *app = scene("harbor"));
    window.rt.update(|app, _| {
        app.rewrite("Look");
        enlarge(app, &one);
    });
    window.settle();
    window.press(Key::Text("p".into()));
    window.settle();
    assert!(window.rt.state.points());
    // Only a press draws nothing.
    pull(&mut window, "/point-ground", [0.5, 0.5], [0.5, 0.5]);
    assert!(!window.rt.elements().iter().any(|it| it.path.ends_with("/point-card")));
    pull(&mut window, "/point-ground", [0.75, 0.5], [0.25, 0.25]);
    assert!(window.rt.elements().iter().any(|it| it.path.ends_with("/point-card")));
    window.press(Key::Text("too dark".into()));
    window.settle();
    assert!(window.shows("too dark"));
    assert_eq!(window.rt.state.written_text(), "Look");
    window.press(Key::Enter);
    window.settle();
    let app = &window.rt.state;
    let area = texts().point_pixels.replace("{x}", "100\u{2013}300").replace("{y}", "50\u{2013}100");
    let area = area.replace("{size}", "400×200");
    assert_eq!(app.written_text(), format!("Look\none.png ({area}): too dark\n"));
    assert_eq!(app.attached[&app.open].files, [one]);
    // One can go on pointing. Escape ends that first, and only then the image goes.
    assert!(app.points());
    window.press(Key::Escape);
    assert!(!window.rt.state.points() && window.rt.state.enlarged.is_some());
    window.press(Key::Escape);
    assert!(window.rt.state.enlarged.is_none());
}

#[test]
fn a_box_on_a_page_says_where_it_is_in_percent() {
    let mut window = Window::new(|app| *app = scene("harbor-page-full"));
    window.settle();
    window.click("/zoom/point");
    window.settle();
    pull(&mut window, "/point-ground", [0.1, 0.2], [0.5, 0.6]);
    window.press(Key::Text("in green".into()));
    window.press(Key::Enter);
    window.settle();
    let area = texts().point_share.replace("{x}", "10\u{2013}50").replace("{y}", "20\u{2013}60");
    let written = window.rt.state.written_text();
    assert!(
        written.contains("chart.html") && written.ends_with(&format!("({area}): in green\n")),
        "{written}"
    );
    assert!(window.rt.state.attached.values().all(|it| it.files.is_empty()));
}
