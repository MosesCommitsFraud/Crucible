//! Pages of HTML that agents drew.

use rune::Key;

use super::{Window, scene, texts};

#[test]
fn a_page_opens_in_full_size_and_is_made_larger() {
    let mut window = Window::new(|app| *app = scene("harbor-page"));
    let labelled = |window: &Window, name: &str| {
        window.rt.elements().iter().any(|it| !it.exiting && it.label.as_deref() == Some(name))
    };
    assert!(labelled(&window, "Runs of the checkout test"));
    window.press_on("the button", |it| it.label.as_deref() == Some(texts().open_full_screen));
    window.settle();
    assert!(window.shows("100%"));
    window.press_on("the button", |it| it.label.as_deref() == Some(texts().zoom_in));
    window.settle();
    assert!(window.shows("125%"));
    window.press(Key::Escape);
    assert!(window.rt.state.enlarged_page.is_none());
}

#[test]
fn a_page_may_be_wider_than_the_messages() {
    let mut window = Window::sized((1600.0, 900.0), |app| *app = scene("harbor-page"));
    let wide = |window: &Window| {
        let elements = window.rt.elements();
        let page = elements.iter().find(|it| it.label.as_deref() == Some("Runs of the checkout test"));
        page.expect("it is there").rect[2]
    };
    assert_eq!(wide(&window), 728.0);
    window.rt.update(|app, _| app.settings.page_width = crate::settings::PageWidth::Wide);
    window.settle();
    assert!(wide(&window) > 900.0);
}
