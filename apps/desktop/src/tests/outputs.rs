//! What a tool gave back at length comes once its step is open.

use super::*;

fn output(app: &App) -> &str {
    let tool = app.chat.items().iter().find_map(|it| match &it.kind {
        ItemKind::Tool(tool) => Some(tool.output.as_str()),
        _ => None,
    });
    tool.unwrap_or_default()
}

#[test]
fn the_rest_of_a_long_output_comes_once_its_step_is_open() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        window.send("tool long");
        window.until(|app| app.chat.items().len() == 2 && !app.chat.working());
        // It came with the events of its turn.
        let whole = output(&window.rt.state).to_owned();
        assert!(whole.len() > 5_000, "{}", whole.len());

        let thread = window.rt.state.open.unwrap();
        window.new_thread();
        window.rt.update(move |app, _| app.open(thread));
        window.until(|app| app.chat.items().len() == 2);
        let end = output(&window.rt.state).to_owned();
        assert!(end.len() <= 1024 && whole.ends_with(&end));

        window.rt.update(|app, _| app.chat.open_all());
        window.until(|app| output(app).len() > 1024);
        assert_eq!(output(&window.rt.state), whole);
    });
}

#[test]
fn an_output_that_does_not_come_says_so_and_is_asked_for_again() {
    let mut window = Window::sized((1280.0, 820.0), |app| *app = scene("output-coming"));
    let texts = texts();
    assert!(window.shows(texts.output_loading));
    let app = &window.rt.state;
    let (thread, item) = (
        app.open.unwrap(),
        app.chat
            .items()
            .iter()
            .find(|it| matches!(&it.kind, ItemKind::Tool(it) if it.output.contains("case_599")))
            .unwrap()
            .id,
    );
    window.rt.update(move |app, _| app.hear(News::Output(thread, item, Err(Reason::NoThread.into()))));
    window.settle();
    assert!(window.shows(texts.because_no_thread) && !window.shows(texts.output_loading));
    // The end stays readable.
    assert!(window.shows("case_599"));
    window.click("/failed/again");
    assert!(window.shows(texts.output_loading));
    window.rt.update(move |app, _| app.hear(News::Output(thread, item, Ok("all of it".into()))));
    window.settle();
    assert!(window.shows("all of it") && !window.shows(texts.output_loading) && !window.shows("case_599"));
}

#[test]
fn a_script_shows_what_it_does_above_what_came_of_it() {
    for (name, result) in [("script", "\"exitCode\":0"), ("script-failed", "cargo is not there")] {
        let window = Window::sized((1280.0, 1200.0), |app| *app = scene(name));
        assert!(window.shows("new Bun.Glob") && window.shows(result), "{name}");
    }
    let window = Window::sized((1280.0, 1200.0), |app| *app = scene("script-running"));
    assert!(window.shows("new Bun.Glob"), "it can be read before anything came of it");
    assert!(!window.shows(texts().no_output));
}
