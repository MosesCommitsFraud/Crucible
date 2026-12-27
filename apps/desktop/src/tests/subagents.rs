//! Everyone who works for a thread, in a tab beside it.

use crucible_client::Update;
use crucible_proto::{Event, Item, ItemId, ItemKind, Thread, ThreadId, ToolState, TurnState};
use rune::Key;

use super::{Window, scene, texts};
use crate::tabs::Tab;

fn has(window: &Window, path: &str) -> bool {
    window.rt.elements().iter().any(|it| !it.exiting && it.path.contains(path))
}

#[test]
fn everyone_who_works_for_a_thread_stands_below_who_gave_the_task() {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor-subagents"));
    window.settle();
    let app = &window.rt.state;
    let open = app.open.unwrap();
    let nested = app.tasks.iter().find(|it| *it.1 != open).map(|it| (*it.0, *it.1)).unwrap();
    let top = |window: &Window, id| window.rect("a line", |it| it.path.ends_with(&format!("/task-{id}")))[1];
    assert!(top(&window, nested.0) > top(&window, nested.1));
    // One that gives a task to whoever gave it one is listed once.
    window.rt.update(move |app, _| {
        app.tasks.insert(open, nested.0);
    });
    window.settle();
    assert!(!has(&window, &format!("/task-{open}")));

    // A line opens its thread beside this one, and the sign at its end opens it here.
    window.click(&format!("/task-{}", nested.0));
    window.settle();
    assert_eq!((window.rt.state.open, window.rt.state.panel.shown), (Some(open), Tab::Thread(nested.0)));
    window.rt.update(|app, _| app.show_beside(Tab::Subagents));
    window.settle();
    window.click(&format!("/task-{}/over/main", nested.0));
    window.settle();
    assert_eq!(window.rt.state.open, Some(nested.0));
}

#[test]
fn a_subagent_of_the_agent_itself_is_read_in_a_tab() {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor-background-details"));
    window.settle();
    assert!(window.shows(texts().background_title));
    window.press_on("the button", |it| it.path.contains("/work-b2/") && it.path.ends_with("/open"));
    window.settle();
    let app = &window.rt.state;
    let Tab::Helper(item) = app.panel.shown else { panic!("another tab is shown") };
    assert!(!app.background, "the window closes");
    let work = app.chat.of_agent(item, true).unwrap();
    let texts_of = |kind: &ItemKind| match kind {
        ItemKind::User { text, .. } | ItemKind::Text { text } => Some(text.clone()),
        _ => None,
    };
    let said: Vec<String> = work.items.iter().filter_map(|it| texts_of(&it.kind)).collect();
    assert!(said[0].starts_with("Read `src/queue.ts`") && said[1].starts_with("I start"), "{said:?}");
    assert!(window.shows(texts().runs_on_its_own));

    // It is listed among those who work for the thread, which leads to it as well.
    window.rt.update(|app, _| app.show_beside(Tab::Subagents));
    window.settle();
    window.click("/agent-toolu_review");
    window.settle();
    assert_eq!(window.rt.state.panel.shown, Tab::Helper(item));
}

#[test]
fn a_subagent_in_the_background_works_until_it_is_over_and_not_until_its_call_is_answered() {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor-background-details"));
    window.settle();
    let said = "Async agent launched successfully. (This tool result is internal metadata.)\nagentId: a1";
    let item = window.rt.state.chat.call("toolu_review").unwrap().0;
    window.rt.update(move |app, _| {
        let mut answered = app.chat.items().iter().find(|it| it.id == item).unwrap().clone();
        if let ItemKind::Tool(tool) = &mut answered.kind {
            (tool.state, tool.output) = (ToolState::Done, said.into());
        }
        answered.ended = Some(app.now);
        app.background = false;
        app.hear(Update::Event { seq: 200, event: Event::Item(answered) }.into());
        app.open_helper(item);
    });
    window.settle();
    let runs = |window: &Window| {
        let app = &window.rt.state;
        let helpers = app.helpers();
        let listed = helpers.iter().find(|it| it.0 == "toolu_review").unwrap().1;
        let turn = app.helper.chat.last_turn().unwrap().state;
        assert_eq!(listed, turn == TurnState::Running);
        listed
    };
    assert!(runs(&window));
    assert!(window.shows(texts().says_working) && !window.shows("Async agent launched"));

    // Its last step is over, and it leaves the background.
    window.rt.update(|app, _| {
        let step = app.chat.call("r2").unwrap().0;
        let mut step = app.chat.items().iter().find(|it| it.id == step).unwrap().clone();
        if let ItemKind::Tool(tool) = &mut step.kind {
            tool.state = ToolState::Done;
        }
        step.ended = Some(app.now);
        app.hear(Update::Event { seq: 201, event: Event::Item(step) }.into());
        let thread = Thread { background: Vec::new(), ..app.thread().unwrap().clone() };
        app.hear(Update::Event { seq: 202, event: Event::Thread(thread) }.into());
    });
    window.settle();
    assert!(!runs(&window));
    assert!(window.shows(texts().todo_done) && !window.shows("Async agent launched"));
}

#[test]
fn a_press_on_a_running_subagent_shows_its_work() {
    // On the card of details, and above the field once the lines there are unfolded.
    for (line, folded) in [("/background/b2/main", false), ("/task-b2", true)] {
        let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor-background-details"));
        window.rt.update(|app, _| app.background = false);
        window.settle();
        if folded {
            window.click("/face/fold");
            window.settle();
        }
        window.click(line);
        window.settle();
        let app = &window.rt.state;
        let item = app.chat.call("toolu_review").unwrap().0;
        assert_eq!(app.panel.shown, Tab::Helper(item), "{line}");
        assert!(app.panel.open && window.shows(texts().runs_on_its_own));
    }
}

#[test]
fn a_subagent_that_goes_on_after_its_turn_is_shown_live() {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor-left-behind"));
    window.settle();
    // Its call has long given an answer, but it works, and that is what everyone who counts them hears.
    let app = &window.rt.state;
    let item = app.chat.call("toolu_review").unwrap().0;
    assert!(app.busy_helpers().is_some());
    assert!(app.helpers().contains(&("toolu_review".into(), true)));
    assert!(window.shows("drain( in packages") && window.shows(texts().agent_runs));
    // The agent itself is at something else.
    assert!(window.shows("I look for its words."));

    window.click("/agent-toolu_review");
    window.settle();
    assert_eq!(window.rt.state.panel.shown, Tab::Helper(item));
    let state = |window: &Window| window.rt.state.helper.chat.last_turn().unwrap().state;
    assert_eq!(state(&window), TurnState::Running);

    // What comes later is seen there at once, and so is the end.
    window.rt.update(|app, _| {
        let last = app.chat.items().last().unwrap().clone();
        let kind = ItemKind::Said { text: "Both are safe.".into(), parent: "toolu_review".into() };
        let said = Item { id: ItemId::new(), started: None, kind, ..last.clone() };
        let mut done = last;
        let ItemKind::Tool(tool) = &mut done.kind else { panic!("{done:?}") };
        (tool.state, done.ended) = (ToolState::Done, Some(app.now));
        let mut thread = app.thread().unwrap().clone();
        thread.background.retain(|it| it.id != "b2");
        for (seq, event) in [(300, Event::Item(said)), (301, Event::Item(done)), (302, Event::Thread(thread))]
        {
            app.hear(Update::Event { seq, event }.into());
        }
    });
    window.settle();
    assert!(window.shows("Both are safe."));
    assert_eq!(state(&window), TurnState::Finished);
    assert!(window.rt.state.busy_helpers().is_none());
}

#[test]
fn the_background_work_closes_with_its_last_task() {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor-backgrounds"));
    window.settle();
    window.click("/background/acts/details");
    window.settle();
    assert!(window.shows(texts().background_title));
    window.rt.update(|app, _| {
        let open = app.open.unwrap();
        app.state.threads.get_mut(&open).unwrap().background.clear();
    });
    window.settle();
    assert!(!window.shows(texts().background_title));
}

#[test]
fn a_command_shows_what_it_wrote_to_its_file() {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor-background-details"));
    window.settle();
    assert!(window.shows("hmr update"));
    window.rt.update(|app, _| {
        let open = app.open.unwrap();
        let lines: Vec<String> = (1..=20).map(|it| format!("line-{it}.")).collect();
        app.saw_written(open, "b3".into(), lines.join("\n") + "\n\n");
        app.saw_written(ThreadId::new(), "b1".into(), "of another thread".into());
    });
    window.settle();
    assert!(window.shows("line-20.") && window.shows("line-9.") && !window.shows("line-8."));
    assert!(!window.shows("of another thread"));
}

#[test]
fn without_subagents_there_is_nothing_to_open() {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor-code"));
    window.settle();
    window.rt.update(|app, _| app.show_beside(Tab::New));
    window.settle();
    window.press(Key::Text("a".into()));
    window.settle();
    assert_eq!(window.rt.state.panel.shown, Tab::New);
    window.rt.update(|app, _| app.show_beside(Tab::Subagents));
    window.settle();
    assert!(window.shows(texts().no_subagents));
}
