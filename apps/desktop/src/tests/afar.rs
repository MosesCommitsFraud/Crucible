//! Files of a thread on another computer.

use std::sync::Arc;

use crucible_proto::{Content, Item, ItemId, ItemKind};
use rune::Tx;

use super::{Window, scene, texts};
use crate::link::News;

fn shows(window: &Window, end: &str) -> bool {
    window.rt.elements().iter().any(|it| it.path.ends_with(end))
}

#[test]
fn an_image_of_another_computer_is_shown_once_it_is_here() {
    let mut window = Window::new(|app| *app = scene("file-afar"));
    window.settle();
    assert!(window.rt.state.elsewhere().is_some() && shows(&window, "/around/picture"));
    // Over the whole window it is the same file.
    window.click("/around/picture");
    window.settle();
    let app = &window.rt.state;
    let path = &app.enlarged.as_ref().unwrap().image().path;
    assert_eq!(path, "/srv/code/api/docs/board.png");
    let file = app.file_here(path, None, 0).unwrap();
    // Nothing of it stays once the thread is left.
    window.rt.update(|app, _| {
        app.enlarged = None;
        app.new_thread(None);
    });
    window.settle();
    assert!(!file.exists());
}

#[test]
fn how_far_a_file_is_and_why_it_does_not_come_is_said() {
    let mut window = Window::new(|app| *app = scene("file-coming"));
    window.settle();
    let far = |got: &str, all: &str| texts().loaded_of.replacen("{}", got, 1).replacen("{}", all, 1);
    let bytes = |it| crate::storage::bytes(it, texts());
    assert!(window.shows(&far(&bytes(12_400_000), &bytes(41_000_000))));

    let mut window = Window::new(|app| *app = scene("file-unfetched"));
    window.settle();
    assert!(window.shows(texts().because_no_file) && !shows(&window, "/coming"));
    window.click("/again");
    window.settle();
    assert!(shows(&window, "/coming"));
}

#[test]
fn an_answer_shows_images_of_the_threads_folder_only() {
    let mut window = Window::new(|app| {
        *app = scene("file-afar");
        let asked = app.chat.items().last().unwrap().clone();
        let text = "![One](docs/one.png)\n\n![Two](/etc/two.png)\n\n![Three](../three.mp4)".into();
        let item = Item { id: ItemId::new(), kind: ItemKind::Text { text }, ..asked };
        let update = crucible_client::Update::Event { seq: 90, event: crucible_proto::Event::Item(item) };
        app.hear(update.into());
        app.pictures.start(Arc::new(|| {}));
    });
    window.settle();
    let app = &window.rt.state;
    let asked = |path: &str| app.here(path, None, 1);
    assert!(asked("/srv/code/api/docs/one.png").is_some());
    assert!(asked("/etc/two.png").is_none() && asked("/srv/code/three.mp4").is_none());
    let named = |source| crate::picture_menu::named_file(app, "/srv/code/api", source);
    assert!(named("docs/one.png").is_some());
    assert!(named("/etc/two.png").is_none() && named("../three.mp4").is_none());
}

#[test]
fn what_only_a_program_here_could_do_is_not_offered_for_its_image() {
    let mut window = Window::new(|app| *app = scene("file-afar"));
    window.settle();
    window.click_secondary("/around/picture");
    window.settle();
    assert!(window.shows(texts().save_image) && !window.shows(texts().open_outside));
}

#[test]
fn a_file_of_another_kind_is_not_brought() {
    let mut window = Window::new(|app| {
        *app = scene("file-afar");
        app.open_file("data.sqlite", None, &mut Tx::default());
        let content = Content::Binary { bytes: 1, version: "1".into() };
        app.hear(News::File(app.open.unwrap(), "data.sqlite".into(), 0, Ok(content)));
    });
    window.settle();
    assert!(!shows(&window, "/coming") && window.shows(texts().no_preview));
}
