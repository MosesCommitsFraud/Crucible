//! What an answer names is dragged into the message.

use crucible_kit::Link;
use crucible_proto::Attachment;
use rune::DragPayload;

use super::*;
use crate::field::chips;

/// Moves over the conversation until a link of this kind lies under the pointer.
fn over(window: &mut Window, wanted: impl Fn(&Link) -> bool) -> [f32; 4] {
    let texts = window.rt.elements().into_iter().filter(|it| it.path.contains("/md-"));
    let places: Vec<_> = texts.map(|it| it.rect).collect();
    for [x, y, wide, high] in places {
        let mut down = y + 6.0;
        while down < y + high {
            let mut along = x + 6.0;
            while along < x + wide {
                window.rt.pointer_move(along, down);
                window.frame();
                if let Some((link, at)) = window.rt.state.over_link.clone().filter(|it| wanted(&it.0)) {
                    let [x, y, wide, high] = at;
                    window.rt.pointer_move(x + wide / 2.0, y + high / 2.0);
                    window.frame();
                    assert_eq!(window.rt.state.over_link.as_ref().map(|it| &it.0), Some(&link));
                    return at;
                }
                along += 16.0;
            }
            down += 10.0;
        }
    }
    panic!("no such link is shown");
}

fn written(window: &Window) -> String {
    chips::source(window.rt.state.draft())
}

#[test]
fn a_file_of_an_answer_is_dragged_into_the_message() {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor"));
    window.settle();
    window.rt.update(|app, _| *app.draft_mut() = TextEdit::new("See"));
    window.settle();
    over(&mut window, |it| matches!(it, Link::File(_)));
    window.hold("/link-handle");
    window.drop_and("/composer-field", 0.5, |window| {
        assert!(window.rt.state.mentioning && window.shows(texts().drop_to_name));
    });
    assert!(written(&window).starts_with("See @") && written(&window).ends_with("queue.ts "));
    assert!(!window.rt.state.mentioning);
}

#[test]
fn a_link_that_is_let_go_elsewhere_names_nothing() {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor"));
    window.settle();
    let [x, y, ..] = over(&mut window, |it| matches!(it, Link::File(_)));
    window.hold("/link-handle");
    window.rt.pointer_move(x, y - 60.0);
    window.frame();
    window.rt.pointer_up(x, y - 60.0);
    window.settle();
    assert_eq!(written(&window), "");
    assert!(!window.rt.state.mentioning);
}

#[test]
fn what_is_carried_says_how_a_message_names_it() {
    use crate::carry::Carried;
    let mut window = Window::new(|app| *app = scene("harbor"));
    window.settle();
    let other = window.rt.state.state.threads.keys().copied().find(|it| Some(*it) != window.rt.state.open);
    let other = other.unwrap();
    let named = window.rt.state.thread_named(other);
    let mut put = |it: Carried| {
        window.rt.update(|app, tx| {
            app.rewrite("");
            assert!(app.takes_carried(&DragPayload::new(it.clone())));
            app.put_carried(&DragPayload::new(it), tx);
        });
        window.settle();
        written(&window)
    };
    assert_eq!(put(Carried::Link(Link::Number("#44".into()))), "#44 ");
    assert_eq!(put(Carried::Link(Link::Web("https://example.com/a".into()))), "https://example.com/a ");
    assert_eq!(put(Carried::Link(Link::Thread(other.to_string()))), format!("{named} "));
    let helper = put(Carried::Helper(crucible_proto::ItemId::new(), "Read the tests".into()));
    assert!(helper.starts_with("[Read the tests](answer:"), "{helper}");
    let gone = ThreadId::new().to_string();
    window.rt.update(|app, _| {
        assert!(!app.takes_carried(&DragPayload::new(Carried::Link(Link::Thread(gone)))));
    });
    let picture = Attachment { name: "one.png".into(), path: "one.png".into(), image: true };
    window.rt.update(|app, tx| app.put_carried(&DragPayload::new(picture), tx));
    assert_eq!(window.rt.state.attached[&window.rt.state.open].files.len(), 1);
}
