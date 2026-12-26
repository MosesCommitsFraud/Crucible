//! The terminals below the chat and in the tabs beside it.

use super::*;
use crate::terminals::Spot;
use crucible_proto::TerminalId;
use crucible_terminal::Pane;

/// What the terminal at hand shows.
fn pane(app: &App) -> Option<&Pane> {
    app.seen.pane(app.shown_terminal()?.id)
}

fn on_screen(app: &App, text: &str) -> bool {
    pane(app).is_some_and(|it| it.text().contains(text))
}

fn has(window: &Window, end: &str) -> bool {
    window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with(end))
}

/// A thread that is done, and its folder.
fn with_thread(test: impl FnOnce(&mut Window) + std::panic::UnwindSafe) {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        window.send("say done");
        window.until(|app| app.thread().is_some() && !app.chat.working());
        test(&mut window);
    });
}

/// Until there are so many and the one at hand can be written in.
#[track_caller]
fn until_there(window: &mut Window, many: usize) -> TerminalId {
    window.until(|app| app.terminals.len() == many && pane(app).is_some_and(|it| it.room().is_some()));
    window.settle();
    window.rt.state.shown_terminal().unwrap().id
}

fn enter(window: &mut Window, words: &str) {
    window.press(Key::Text(words.into()));
    window.press(Key::Enter);
}

#[test]
fn a_terminal_runs_below_the_chat() {
    with_thread(|window| {
        let send = |window: &Window| window.rect("send", |it| it.path.ends_with("/controls/send"))[1];
        window.settle();
        let alone = send(window);
        window.command('j');
        let first = until_there(window, 1);
        assert!(pane(&window.rt.state).unwrap().is_focused());
        assert_eq!(alone - send(window), 280.0, "the chat makes room");

        // What is typed goes to the shell, and not into the message.
        enter(window, "echo one");
        window.until(|app| on_screen(app, "\none\n"));
        assert_eq!(window.rt.state.draft().text, "");

        // Larger letters leave it less room, and it hears of that at once.
        let room = |window: &Window| pane(&window.rt.state).unwrap().room().unwrap();
        let before = room(window);
        window.rt.update(|app, _| app.settings.code_size = 18);
        window.settle();
        assert!(room(window).0 < before.0 && room(window).1 < before.1);
        window.rt.update(|app, _| app.settings.code_size = 13);
        window.settle();
        assert_eq!(room(window), before);
        // A shell draws its prompt again for each size, and one that was broken in two may take the line above it
        // along. So what is looked for later is written after that.
        enter(window, "echo two");
        window.until(|app| on_screen(app, "\ntwo\n"));

        // It goes on while it is hidden, and the message has the keyboard again.
        window.click("/panes/tools/hide");
        window.settle();
        assert!(!has(window, "/drawer") && window.rt.state.seen.pane(first).is_none());
        window.press(Key::Text("more".into()));
        assert_eq!(window.rt.state.draft().text, "more");
        window.command('j');
        window.until(|app| on_screen(app, "\ntwo\n"));

        // A second one has a screen of its own, and the first one comes back when it is closed.
        window.settle();
        window.click("/panes/tools/new");
        let second = until_there(window, 2);
        assert!(second != first && !on_screen(&window.rt.state, "\ntwo\n"));
        window.click(&format!("/line-{second}/ends/close"));
        window.settle();
        window.click("/buttons/act");
        window.until(|app| app.terminals.len() == 1);
        assert_eq!(window.rt.state.shown_terminal().unwrap().id, first);

        // Its program decides when it ends. Without one there is nothing below the chat.
        window.until(|app| on_screen(app, "\ntwo\n"));
        window.settle();
        window.click("/screen");
        enter(window, "exit");
        window.until(|app| app.terminals.is_empty());
        window.settle();
        assert!(!window.rt.state.shows_terminal() && !has(window, "/drawer"));
        assert_eq!(window.rt.state.problem, None);
    });
}

#[test]
fn terminals_share_the_view_and_the_next_one_takes_the_place_of_one_that_ends() {
    with_thread(|window| {
        window.command('j');
        let first = until_there(window, 1);
        let room = |window: &Window, id| window.rt.state.seen.pane(id).and_then(Pane::room).unwrap();
        let (columns, rows) = room(window, first);
        window.click("/panes/tools/split-beside");
        let second = until_there(window, 2);
        assert!(room(window, first).0 < columns && room(window, first).1 == rows);
        let group = |window: &Window| window.rt.state.group(Spot::Below).unwrap().ids.clone();
        assert_eq!(group(window), [first, second]);

        // The new one has the keyboard, and each its own output.
        enter(window, "echo other");
        window.until(|app| on_screen(app, "\nother\n"));
        assert!(!window.rt.state.seen.pane(first).unwrap().text().contains("other"));

        // The keys open another one next to it, now below each other.
        window.rt.key(KeyEvent {
            key: Key::Command('d'),
            mods: Mods { cmd: true, shift: true, ..Mods::default() },
        });
        let third = until_there(window, 3);
        assert_eq!(group(window), [first, second, third]);
        assert!(window.rt.state.group(Spot::Below).unwrap().stacked && room(window, first).1 < rows);
        window.rt.update(move |app, tx| app.type_in(first, tx));
        window.settle();

        // One that ends leaves the keyboard to the one after it, and its shell goes on. What it said
        // before may be gone: zsh wipes lines above its prompt when the width changes.
        enter(window, "exit");
        assert_eq!(until_there(window, 2), second);
        enter(window, "echo again");
        window.until(|app| on_screen(app, "\nagain\n"));

        // They are still like this in the next window.
        let kept = serde_json::to_string(&window.rt.state.racks).unwrap();
        let racks: Vec<crate::terminals::Rack> = serde_json::from_str(&kept).unwrap();
        assert_eq!(racks, window.rt.state.racks);
    });
}

#[test]
fn a_terminal_of_the_project_is_there_in_all_of_its_threads() {
    with_thread(|window| {
        // One for the new thread starts in the project.
        let first = window.rt.state.open;
        window.new_thread();
        window.command('j');
        let shared = until_there(window, 1);
        assert!(matches!(window.rt.state.terminals[0].place, TerminalPlace::Project { .. }));
        window.send("say two");
        window.until(|app| app.thread().is_some() && app.open != first);
        window.settle();
        // It is still below the thread that came of it, and closed in the others.
        assert!(window.rt.state.shows_terminal() && window.rt.state.seen.pane(shared).is_some());
        window.rt.update(move |app, _| app.open(first.unwrap()));
        window.settle();
        assert!(!window.rt.state.shows_terminal());
        window.command('j');
        assert_eq!(until_there(window, 1), shared);

        // With the keyboard in a terminal, the same keys open another one, and that is the thread's own.
        window.command('n');
        let own = until_there(window, 2);
        assert!(own != shared && window.rt.state.open == first);
        window.rt.update(|app, _| app.new_thread(None));
        assert!(!window.rt.state.shows_terminal());
        let known: Vec<_> = window.rt.state.own_terminals().map(|it| it.id).collect();
        assert_eq!(known, [shared]);
    });
}

#[test]
fn a_terminal_in_a_tab_is_none_of_those_below_the_chat() {
    with_thread(|window| {
        window.command('j');
        let below = until_there(window, 1);
        window.click("/panels/right-panel");
        window.settle();
        window.click("/surfaces/terminal");
        window.until(|app| app.terminals.len() == 2 && matches!(app.panel.shown, Tab::Terminal(_)));
        window.until(|app| pane(app).is_some_and(|it| it.room().is_some()));
        window.settle();
        let Tab::Terminal(tab) = window.rt.state.panel.shown else { panic!("no tab") };
        assert!(tab != below && window.rt.state.shown_terminal().unwrap().id == tab);
        assert_eq!(window.rt.state.group(Spot::Below).unwrap().ids, [below]);
        assert!(window.rt.state.seen.pane(below).is_some(), "both are seen");

        // With the only tab, the panel goes as well.
        enter(window, "exit");
        window.until(|app| app.terminals.len() == 1);
        assert!(window.rt.state.panel.shown == Tab::New && !window.rt.state.panel.open);
        assert!(window.rt.state.group(Spot::Below).is_some());
    });
}

#[test]
fn the_edge_of_the_terminals_makes_them_higher() {
    let mut window = Window::new(|app| *app = scene("terminal"));
    window.settle();
    let high = |window: &Window| window.rect("them", |it| it.path.ends_with("/drawer"))[3];
    let mut pull = |by: f32| {
        let [x, y, wide, tall] = window.rect("the edge", |it| it.path.ends_with("/drawer/edge"));
        let (x, y) = (x + wide / 2.0, y + tall / 2.0);
        window.rt.pointer_move(x, y);
        window.rt.pointer_down(x, y);
        window.frame();
        window.rt.pointer_move(x, y - by);
        window.frame();
        window.rt.pointer_up(x, y - by);
        window.settle();
        high(&window)
    };
    assert_eq!(pull(60.0), 340.0);
    assert_eq!(pull(-400.0), 180.0);
    // What is written stays in sight.
    let most = pull(2000.0);
    assert!((500.0..=615.0).contains(&most), "{most}");
    let send = window.rect("send", |it| it.path.ends_with("/controls/send"));
    let below = window.rect("them", |it| it.path.ends_with("/drawer"));
    assert!(send[1] > size::BAR && send[1] + send[3] <= below[1]);
}

#[test]
fn a_terminal_starts_the_shell_that_was_chosen() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        window.send("say done");
        window.until(|app| app.thread().is_some() && app.programs.iter().any(|it| !it.agent));
        let chosen = window.rt.state.programs.iter().find(|it| !it.agent).unwrap().id.clone();
        window.rt.state.shell = Some(chosen.clone());
        window.command('j');
        window.until(|app| app.shown_terminal().is_some());
        let shown = window.rt.state.shown_terminal().unwrap().clone();
        assert!(!shown.ended && window.rt.state.problem.is_none(), "{chosen}: {shown:?}");
    });
}

#[test]
fn the_shown_tab_stays_in_view_also_when_its_title_grows() {
    let mut window = Window::new(|app| {
        *app = scene("terminal-tabs");
        app.terminals[0].title = "a title that is as long as a path".into();
    });
    let in_view = |window: &mut Window| {
        window.settle();
        let Tab::Terminal(shown) = window.rt.state.panel.shown else { panic!("no terminal") };
        let close = format!("/tab-{shown}/ends");
        let [x, _, width, _] = window.rect("its button", |it| it.path.ends_with(&close));
        let [left, _, room, _] = window.rect("the tabs", |it| it.path.ends_with("/tabs/open-tabs"));
        assert!(left <= x && x + width <= left + room, "{x} is not in {left} and {room}");
    };
    in_view(&mut window);
    window.rt.update(|app, _| {
        app.terminals.last_mut().unwrap().title = "another title as long as a path".into();
    });
    in_view(&mut window);
    // Also after the tabs were gone in between.
    window.click("/tabs/panels/right-panel");
    window.settle();
    window.click("/header/panels/right-panel");
    in_view(&mut window);
}

#[test]
fn selected_text_of_a_terminal_goes_into_the_message() {
    let mut window = Window::new(|app| *app = scene("terminal"));
    window.settle();
    let [x, y, _, high] = window.rect("the screen", |it| it.path.ends_with("/screen"));
    // The second line, up to its start, where the edge of the list lies above it.
    window.rt.pointer_move(x + 400.0, y + 25.0);
    window.rt.pointer_down(x + 400.0, y + 25.0);
    window.rt.pointer_move(x - 100.0, y + 25.0);
    window.rt.pointer_up(x - 100.0, y + 25.0);
    window.settle();
    // The program keeps its size, or it would draw anew and drop what is selected.
    let [_, _, _, after] = window.rect("the screen", |it| it.path.ends_with("/screen"));
    assert_eq!(after, high);
    window.click("/float/acts/quote");
    window.settle();
    window.press(Key::Text("Why?".into()));
    assert_eq!(window.rt.state.draft().text, "```\n   Compiling logger v0.3.1\n```\n\nWhy?");
}

#[test]
fn a_search_goes_up_in_what_the_terminal_has_shown() {
    let mut window = Window::new(|app| *app = scene("terminal-tabs"));
    let selected = |window: &Window| pane(&window.rt.state).unwrap().selected();
    window.command('f');
    window.settle();
    window.press(Key::Text("LOG".into()));
    assert!(window.shows("9 / 9"));
    window.press(Key::Enter);
    assert!(window.shows("8 / 9"));
    window.press(Key::Text("ger v".into()));
    assert!(window.shows("1 / 1"));
    assert_eq!(selected(&window).as_deref(), Some("logger v"));
    window.press(Key::Escape);
    window.settle();
    assert!(!window.shows("1 / 1"));
    assert!(selected(&window).is_some(), "it stays selected");
    assert!(pane(&window.rt.state).unwrap().is_focused());
}

#[test]
fn files_and_addresses_in_a_terminal_open_with_a_click() {
    let mut window = Window::new(|app| {
        *app = scene("terminal");
        let pane = crucible_terminal::Pane::default();
        let output = b"see https://example.com/a.\r\n  --> log/writer.rs:3:5\r\n".to_vec();
        pane.sink(|| {})(TerminalData::Start { columns: 64, rows: 36, output });
        let shown = app.terminals[0].id;
        *app.seen.pane_mut(shown).unwrap() = pane;
        app.files.list(Files { paths: vec!["src/log/writer.rs".into()], cut: false });
    });
    window.settle();
    let [x, y, ..] = window.rect("the screen", |it| it.path.ends_with("/screen"));
    let lines = |window: &Window| {
        window.rt.elements().iter().filter(|it| it.path.contains("/screen/page/link-")).count()
    };
    window.rt.physical_input(rune::PhysicalInput::Modifiers(Mods { cmd: true, ..Mods::default() }));
    window.rt.pointer_move(x + 60.0, y + 8.0);
    window.frame();
    assert_eq!(lines(&window), 1);
    window.press_at(x + 60.0, y + 8.0);
    assert_eq!(window.rt.take_url_requests(), ["https://example.com/a"]);
    // Without the key as well, unless the pointer goes on to select.
    window.rt.physical_input(rune::PhysicalInput::Modifiers(Mods::default()));
    window.press_at(x + 120.0, y + 8.0);
    assert_eq!(window.rt.take_url_requests(), ["https://example.com/a"]);
    window.rt.pointer_down(x + 60.0, y + 8.0);
    window.rt.pointer_move(x + 120.0, y + 8.0);
    window.rt.pointer_up(x + 120.0, y + 8.0);
    window.frame();
    assert!(window.rt.take_url_requests().is_empty());
    window.press_at(x + 70.0, y + 25.0);
    assert_eq!(window.rt.state.files.opened(), Some("src/log/writer.rs"));
    assert!(window.rt.state.panel.shown.is_files());
}

#[test]
fn the_menu_of_a_terminal_selects_and_goes_to_the_end() {
    let mut window = Window::new(|app| {
        *app = scene("terminal");
        let output: String = (1..=80).map(|it| format!("line {it}\r\n")).collect();
        let shown = app.terminals[0].id;
        *app.seen.pane_mut(shown).unwrap() = Pane::shown(64, 20, &output);
    });
    window.settle();
    let choose = |window: &mut Window, item: &str| {
        let [x, y, ..] = window.rect("the screen", |it| it.path.ends_with("/screen"));
        window.rt.secondary_down(x + 60.0, y + 30.0);
        window.rt.secondary_up(x + 60.0, y + 30.0);
        window.settle();
        window.click(item);
        window.settle();
    };
    choose(&mut window, "/select-all");
    let selected = pane(&window.rt.state).unwrap().selected().unwrap();
    assert!(selected.starts_with("line 1\nline 2\n") && selected.contains("line 80"));

    // It goes into the message, and that has the keyboard then.
    choose(&mut window, "/add-to-chat");
    assert!(window.rt.state.draft().text.contains("line 80"));
    let [x, y, ..] = window.rect("the screen", |it| it.path.ends_with("/screen"));
    window.rt.wheel_xy(x + 60.0, y + 30.0, 0.0, 400.0);
    window.settle();
    assert!(!on_screen(&window.rt.state, "line 80"));
    choose(&mut window, "/to-latest");
    assert!(on_screen(&window.rt.state, "line 80"));
    assert!(!has(&window, "/to-latest"));
}

#[test]
fn keys_copy_and_go_through_what_a_terminal_has_shown() {
    let mut window = Window::new(|app| {
        *app = scene("terminal");
        let output: String = (1..=80).map(|it| format!("line {it}\r\n")).collect();
        let shown = app.terminals[0].id;
        *app.seen.pane_mut(shown).unwrap() = Pane::shown(64, 20, &output);
    });
    window.settle();
    let [x, y, ..] = window.rect("the screen", |it| it.path.ends_with("/screen"));
    window.press_at(x + 60.0, y + 30.0);
    let clipboard = rune::clipboard::memory();
    window.rt.use_clipboard(&clipboard);
    let mac = cfg!(target_os = "macos");
    let command = Mods { cmd: true, ctrl: !mac, ..Mods::default() };
    let shift = Mods { shift: true, ..Mods::default() };
    let both = Mods { shift: true, ..command };
    let press = |window: &mut Window, key: Key, mods: Mods| {
        window.rt.key(KeyEvent { key, mods });
        window.frame();
    };
    press(&mut window, Key::Home, both);
    assert!(on_screen(&window.rt.state, "line 1\n"));
    press(&mut window, Key::PageDown, shift);
    assert!(!on_screen(&window.rt.state, "line 1\n") && !on_screen(&window.rt.state, "line 80\n"));
    press(&mut window, Key::End, both);
    assert!(on_screen(&window.rt.state, "line 80\n"));

    press(&mut window, Key::Command('a'), if mac { command } else { both });
    let selected = |window: &Window| pane(&window.rt.state).unwrap().selected();
    assert!(selected(&window).unwrap().starts_with("line 1\nline 2\n"));
    press(&mut window, Key::Command('c'), command);
    assert!(clipboard.text().unwrap().contains("line 80"));
    assert_eq!(selected(&window).is_some(), mac, "the next press stops the program");
    // Programs such as tmux begin their keys with it.
    let sidebar = window.rt.state.sidebar;
    press(&mut window, Key::Command('b'), command);
    assert_eq!(window.rt.state.sidebar == sidebar, !mac);
}

#[test]
fn a_command_of_an_answer_runs_in_a_terminal() {
    with_thread(|window| {
        let folder = PathBuf::from(&window.rt.state.thread().unwrap().workdir);
        window.rt.update(|app, tx| app.run_in_terminal("mkdir a-b-c", tx));
        until_there(window, 1);
        // By what it does: a line above the prompt may go when the shell draws that again for another size.
        window.until(|_| folder.join("a-b-c").is_dir());
    });
}

#[test]
fn a_thread_gives_the_keyboard_back_to_its_terminal() {
    with_thread(|window| {
        let first = window.rt.state.open.unwrap();
        window.new_thread();
        window.send("say done as well");
        window.until(|app| {
            app.open.is_some_and(|it| it != first && app.state.turns.contains_key(&it)) && !app.chat.working()
        });
        window.settle();
        let second = window.rt.state.open.unwrap();
        window.command('j');
        until_there(window, 1);
        let to = |window: &mut Window, thread: ThreadId| {
            window.press_on("the row", |it| {
                it.path.contains("/sidebar") && it.path.ends_with(&thread.to_string())
            });
            window.until(|app| app.open == Some(thread));
            window.settle();
        };
        to(window, first);
        assert!(window.rt.state.draft().focused);
        to(window, second);
        assert!(pane(&window.rt.state).unwrap().is_focused());
        // Whoever went back to the message comes back to it.
        window.click("/line/text/input");
        window.settle();
        to(window, first);
        to(window, second);
        assert!(window.rt.state.draft().focused);
    });
}
