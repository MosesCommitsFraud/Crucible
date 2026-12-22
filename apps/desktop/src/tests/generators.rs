//! Services that only write, from the settings to their server.

use std::io::{Read, Write};
use std::net::TcpListener;

use crucible_proto::Reason;
use rune::TextEdit;

use super::*;
use crate::generators::Form;
use crate::picker::{Wish, picked};
use crate::settings::Page;

/// A service with two models. It wants a key, and one of the models never answers.
fn service() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1/", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut said = Vec::new();
            let (head, body) = loop {
                let mut part = [0; 4096];
                let length = stream.read(&mut part).unwrap();
                said.extend_from_slice(&part[..length]);
                let text = String::from_utf8_lossy(&said).into_owned();
                let Some((head, body)) = text.split_once("\r\n\r\n") else { continue };
                let wanted = head.to_lowercase();
                let wanted = wanted.lines().find_map(|it| it.strip_prefix("content-length: "));
                if body.len() >= wanted.map_or(0, |it| it.parse().unwrap()) {
                    break (head.to_owned(), body.to_owned());
                }
            };
            let (status, answer) = if !head.contains("Bearer right") {
                (401, r#"{"error":{"message":"No such key."}}"#)
            } else if head.starts_with("GET /v1/models ") {
                (200, r#"{"data":[{"id":"small"},{"id":"broken"}]}"#)
            } else if body.contains("broken") {
                (500, "{}")
            } else {
                (200, r#"{"choices":[{"message":{"content":"OK"}}]}"#)
            };
            let head =
                format!("HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close", answer.len());
            stream.write_all(format!("{head}\r\n\r\n{answer}").as_bytes()).unwrap();
        }
    });
    url
}

fn write(window: &mut Window, of: fn(&mut Form) -> &mut TextEdit, words: &str) {
    window.rt.update(|app, _| *app.generator_field(of) = TextEdit::new(words));
    window.settle();
}

fn there(window: &Window, end: &str) -> bool {
    window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with(end))
}

#[test]
fn a_service_is_set_up_tried_and_removed() {
    with_daemon(|profile| {
        let mut window = Window::connected(profile);
        window.rt.update(|app, _| app.show_page(Page::Agents));
        window.until(|app| app.writing.is_some());
        window.settle();
        assert!(window.shows(texts().generators_none));

        window.click("/generators/head/add");
        window.click("/service-3");
        assert!(there(&window, "/generator-url"));
        window.click("/buttons/act");
        assert!(!window.rt.state.generators.form.as_ref().unwrap().is_busy(), "there is no address yet");
        let url = service();
        write(&mut window, |it| &mut it.url, &url);
        write(&mut window, |it| &mut it.key, "wrong");
        window.click("/buttons/act");
        window.until(|app| app.generators.form.as_ref().unwrap().problem().is_some());
        window.settle();
        assert!(window.shows("No such key.") && window.rt.state.generators.accounts.is_empty());

        write(&mut window, |it| &mut it.key, "right");
        assert!(!window.shows("No such key."), "it was about another one");
        write(&mut window, |it| &mut it.name, "Mine");
        window.click("/buttons/act");
        window.until(|app| app.generators.form.as_ref().unwrap().kept);
        window.settle();
        let kept = window.rt.state.writing.as_ref().unwrap().generators[0].clone();
        assert_eq!((kept.called(), kept.key.as_str(), kept.has_key), ("Mine", "", true));
        assert_eq!(kept.models.len(), 2);
        assert!(window.shows("Mine") && !there(&window, "/writes/room/test"), "an agent writes so far");

        for (model, fine) in [("broken", false), ("small", true)] {
            let chosen = Chosen {
                account: kept.id.clone(),
                model: model.into(),
                effort: None,
                extras: Default::default(),
            };
            window.rt.update(|app, _| app.choose_default(Wish::Writer, Some(chosen)));
            window.settle();
            let (account, now) = picked(&window.rt.state, Wish::Writer).unwrap();
            assert_eq!((account.name.as_str(), now.id.as_str()), ("Mine", model));
            window.click("/writes/room/test");
            let tried = |app: &App| {
                let trial = app.generators.form.as_ref()?.trial("openai-compatible", model)?;
                trial.answer.clone()
            };
            window.until(|app| tried(app).is_some());
            let answer = tried(&window.rt.state).unwrap();
            assert_eq!(answer.is_ok(), fine, "{answer:?}");
        }
        window.click("/buttons/act");
        assert!(window.rt.state.generators.form.is_none());

        window.click("/end/choice");
        window.until(|app| app.generators.accounts[0].off());
        window.until(|app| app.writer(Wish::Writer).is_none_or(|it| it.account != "openai-compatible"));

        window.rt.update(|app, _| app.generators.removing = Some(kept.id.clone()));
        window.settle();
        window.click("/buttons/act");
        window.until(|app| app.generators.accounts.is_empty());
        assert_eq!(window.rt.state.problem, None);
    });
}

#[test]
fn the_models_of_a_service_are_searched_and_one_changed_keeps_its_key() {
    let mut window = Window::sized((1280.0, 820.0), |app| *app = scene("generator-models"));
    window.settle();
    assert!(window.shows("Google: Gemma 4 27B") && window.shows("10 "));
    window.rt.update(|app, _| app.generators.listed.as_mut().unwrap().search = TextEdit::new("GLM"));
    window.settle();
    assert!(!window.shows("Google: Gemma 4 27B") && window.shows("Z.AI: GLM 6 Air"));
    window.click("/buttons/act");
    assert!(window.rt.state.generators.listed.is_none());

    window.rt.update(|app, _| app.edit_generator("openrouter"));
    window.settle();
    assert!(!there(&window, "/generator-url") && !there(&window, "/service-0"));
    let form = window.rt.state.generators.form.as_ref().unwrap();
    assert!(form.can_connect(), "the key that is there stays");
    let written = form.written();
    assert_eq!((written.url.as_str(), written.key.as_str()), ("https://openrouter.ai/api/v1", ""));
    let gone = Reason::NoGenerator.into();
    window.rt.update(|app, _| app.generators.form.as_mut().unwrap().refuse(gone));
    window.settle();
    assert!(window.shows(texts().because_no_generator));
}
