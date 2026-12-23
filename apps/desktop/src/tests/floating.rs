//! The browser above the chat: when it comes, where it goes, and how it gets back beside the chat.

use crucible_client::Update;
use crucible_proto::{Event, Item, ItemId, ItemKind, Tool, ToolState, TurnId};

use super::{Window, scene};
use crate::tabs::Tab;

const FLOATS: &str = "/chat/floating";

fn window(name: &'static str) -> Window {
    let mut window = Window::new(move |app| *app = scene(name));
    window.settle();
    window
}

fn place(window: &Window) -> Option<[f32; 4]> {
    window.rt.elements().iter().find(|it| !it.exiting && it.path.ends_with(FLOATS)).map(|it| it.rect)
}

/// An agent of the open thread opened a page.
fn opened(window: &mut Window, call: &str, input: serde_json::Value) {
    let thread = window.rt.state.open.unwrap();
    let tool = Tool {
        call: call.into(),
        name: "mcp__crucible__browser_open".into(),
        class: Default::default(),
        title: String::new(),
        input,
        output: String::new(),
        diff: None,
        state: ToolState::Done,
        parent: None,
        images: Vec::new(),
    };
    let kind = ItemKind::Tool(tool);
    let item = Item { id: ItemId::new(), thread, turn: TurnId::new(), started: None, ended: None, kind };
    window.rt.update(|app, _| app.hear(Update::Event { seq: 900, event: Event::Item(item) }.into()));
    window.settle();
}

#[test]
fn a_page_goes_on_above_the_chat_when_the_panel_closes() {
    let mut window = window("browser");
    assert_eq!(place(&window), None);
    window.rt.update(|app, _| app.toggle_beside());
    window.settle();
    let [x, y, wide, high] = place(&window).unwrap();
    let page = window.rt.state.browser.page_size();
    assert!((wide / high - page.0 / page.1).abs() < 0.05, "it has the shape of the page: {wide}x{high}");
    // It moves by its point, and a corner makes it larger.
    window.click("/floating/hold");
    window.settle();
    window.click("/floating/ways/dock");
    window.settle();
    assert_eq!((place(&window), window.rt.state.panel.shown.is_browser()), (None, true));
    assert!(window.rt.state.beside());
    window.click("/browser-bar/float");
    window.settle();
    assert_eq!(place(&window).map(|it| (it[0], it[1])), Some((x, y)));
    let pull = |window: &mut Window, path: &str, (dx, dy): (f32, f32)| {
        let [x, y, wide, high] = window.rect(path, |it| it.path.ends_with(path));
        let (x, y) = (x + wide / 2.0, y + high / 2.0);
        window.rt.pointer_move(x, y);
        window.settle();
        window.rt.pointer_down(x, y);
        window.rt.pointer_move(x + dx / 2.0, y + dy / 2.0);
        window.rt.pointer_move(x + dx, y + dy);
        window.settle();
        window.rt.pointer_up(x + dx, y + dy);
        window.settle();
    };
    pull(&mut window, "/floating/west", (-40.0, 0.0));
    let wider = place(&window).unwrap();
    assert_eq!((wider[0], wider[2]), (x - 40.0, wide + 40.0));
    window.click("/floating/hold");
    window.settle();
    window.click("/floating/ways/close");
    window.settle();
    assert_eq!(place(&window), None);
    // Without it, the panel only closes.
    window.rt.update(|app, _| {
        app.settings.browsing.floats = false;
        app.show_beside(Tab::Browser);
        app.close_beside();
    });
    window.settle();
    assert_eq!(place(&window), None);
}

#[test]
fn a_page_an_agent_opens_comes_above_the_chat() {
    let mut window = window("browser");
    // Beside the chat it is seen already.
    opened(&mut window, "1", serde_json::json!({}));
    assert_eq!(place(&window), None);
    window.rt.update(|app, _| {
        app.settings.browsing.floats = false;
        app.close_beside();
        app.close_float();
    });
    opened(&mut window, "2", serde_json::json!({}));
    assert_eq!(place(&window), None);
    window.rt.update(|app, _| app.settings.browsing.floats = true);
    opened(&mut window, "3", serde_json::json!({ "background": true }));
    assert_eq!(place(&window), None);
    opened(&mut window, "4", serde_json::json!({}));
    assert!(place(&window).is_some());
    // Closed, it does not come back for the same page.
    window.rt.update(|app, _| app.close_float());
    opened(&mut window, "4", serde_json::json!({}));
    assert_eq!(place(&window), None);
    // One without a page has nothing to show.
    window.rt.update(|app, _| {
        app.show_beside(Tab::Browser);
        app.browser = Default::default();
        app.close_beside();
    });
    window.settle();
    assert_eq!(place(&window), None);
}
